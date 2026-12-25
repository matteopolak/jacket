//! `unused_parameter`: a parameter the procedure's body never uses.
//!
//! Callers compute and pass a value for nothing, and readers wonder what it is for. Remove
//! it, or start its name with `_` when the signature is fixed by something else.
//!
//! Many signatures are fixed from outside, so this only looks at procedures whose every
//! caller is in view: named procedures that are only ever called (never taken as a value,
//! which could make them callbacks), that something calls, that are not overloaded (an
//! overload set shares a shape), not exported from a module (its users are elsewhere), and
//! not `#c_call`, `#program_export`, `#foreign`, `#expand` (which `for_expansion` must be),
//! operators or the entry point.
//! Procedures with notes (other than `@jailint_allow`) are skipped too: metaprograms find procedures by their notes and
//! call them with a fixed signature. Empty bodies (stubs), bodies with `#insert` (inserted
//! code may use any parameter) and parameters whose type has a `$` (the argument settles a
//! polymorphic type) are left alone.
//!
//! A procedure with a variant is skipped as well: platform variants behind `#if` and
//! build-selected backends in other files share one signature, so a parameter one variant
//! ignores is another's. A variant is another definition of the same name whose parameters
//! have the same names in the same order (types may differ across platforms), either in the
//! same file (the `#if` branch the build did not select) or in a `.jai` file that a file of the
//! same module names with `#load` or `#import,file` but the build does not load (the other
//! platform's file, named in the branch that was not selected). Those files are read once per
//! compile; no other file is. Overload sets are skipped by the compiler's own view of the
//! scope.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::ast::walk::Node;
use crate::ast::{Ident, StmtKind};
use crate::fxhash::HashMap;
use crate::intern::Sym;
use crate::lexer::{P, Tok};
use crate::lints::{Edit, Fix};
use crate::meaning::{Finding, ProcSite, Recorded, Site, State};
use crate::sema::scope::EntityKind;
use crate::source::Span;

pub fn check(cx: &Site, state: &State, out: &mut Vec<Finding>) {
    if cx.generated() {
        return;
    }

    for p in &cx.procs {
        if !p.clean || p.is_macro || !eligible(cx, p) {
            continue;
        }

        let h = p.header;

        // An empty body is a stub or a placeholder: its signature is the point.
        if p.body.stmts.is_empty() {
            continue;
        }

        // Code `#insert`ed into the body may use any parameter.
        if cx.has_insert(p.body.span.start, p.body.span.end) {
            continue;
        }

        let proc_name = p
            .decl
            .and_then(|d| d.names.first())
            .map_or("", |n| n.name.as_str());
        // Looked up lazily: it reads files, and most procedures have no unused parameter.
        let mut variant = None;

        for param in &h.params {
            let Some(name) = param.name else {
                continue;
            };

            if name.name.as_str().starts_with('_') || param.baked || param.auto_bake {
                continue;
            }

            // `x: [$N] $T`: the argument is how the call settles `N` and `T`.
            if cx.has_dollar(param.span) {
                continue;
            }

            let ents = cx.locals(param.span);

            if ents.is_empty() {
                continue;
            }

            if ents.iter().any(|&e| cx.compiler.is_used(e)) || written_again(cx, p, name) {
                continue;
            }

            if *variant.get_or_insert_with(|| has_variant(cx, state, p, proc_name)) {
                break;
            }

            out.push(Finding {
                start: name.span.start as usize,
                end: name.span.end as usize,
                message: format!("unused parameter `{}`", name.name),
                label: None,
                help: Some(
                    "start its name with `_` if the signature must stay, or remove it".into(),
                ),
                alternatives: Vec::new(),
                fix: Some(Fix {
                    title: format!("rename `{0}` to `_{0}`", name.name),
                    edits: vec![Edit {
                        start: name.span.start as usize,
                        end: name.span.start as usize,
                        text: "_".into(),
                    }],
                    machine_applicable: false,
                }),
            });
        }
    }
}

/// The parameter's name is written in the signature or the body, in skipped code too. A local
/// of the body that takes the name over ends the parameter's part of it: what follows that
/// declaration means the local, while its value still means the parameter.
fn written_again(cx: &Site, p: &ProcSite, name: Ident) -> bool {
    let start = p.header.span.start;
    let shadow = p.body.stmts.iter().find_map(|stmt| match &stmt.kind {
        StmtKind::Decl(d) => d
            .names
            .iter()
            .find(|n| n.name == name.name)
            .map(|n| (n.span, stmt.span.end)),
        _ => None,
    });

    match shadow {
        Some((local, end)) => {
            cx.mentions(name.name, start, local.start, name.span)
                || cx.mentions(name.name, local.end, end, name.span)
        }
        None => cx.mentions(name.name, start, p.body.span.end, name.span),
    }
}

/// The body of the procedure `inner` is declared in, if it is nested in one.
fn enclosing(cx: &Site, inner: Span) -> Option<Span> {
    cx.procs
        .iter()
        .map(|p| p.body.span)
        .filter(|body| body.start <= inner.start && inner.end <= body.end)
        .min_by_key(|body| body.end - body.start)
}

fn eligible(cx: &Site, p: &ProcSite) -> bool {
    let h = p.header;
    let f = &h.flags;
    let Some(decl) = p.decl else {
        return false;
    };

    if f.c_call()
        || f.expand()
        || f.compiler()
        || f.intrinsic()
        || f.elsewhere.is_some()
        || f.program_export.is_some()
        || f.cpp_method()
        || f.runtime_support()
        || h.foreign.is_some()
        || h.operator.is_some()
        || read_by_tools(&h.notes)
        || read_by_tools(&decl.notes)
        || h.params.iter().any(|q| read_by_tools(&q.notes))
    {
        return false;
    }

    let name = decl.names.first().map_or("", |n| n.name.as_str());

    // The program's entry point is called by the runtime, not by anything in view.
    if name == cx.compiler.options.entry_point {
        return false;
    }

    let ids = cx.procs_with_header(h.span);

    if ids.is_empty() {
        return false;
    }

    let compiler = cx.compiler;
    let Some(file) = compiler.src.files.iter().find(|f| f.id == cx.file) else {
        return false;
    };
    let module_scope = compiler.ns.modules[file.module.0 as usize].scope;
    let in_main = Some(file.module) == compiler.ns.main_module;

    for &id in &*ids {
        let info = compiler.proc(id);
        // The name as the file and its module see it (a `#scope_file` overload lives in the
        // file's scope, a public one in the module's).
        let mut seen = None;

        for sc in [info.scope, file.scope, module_scope] {
            for &e in compiler.scope_names(sc, info.name).into_iter().flatten() {
                crate::stats::SHARED_NAME_PROBES.bump();

                // Overloads share a shape. A second one answers it: going through the rest for each
                // of them would look at every pair.
                if *seen.get_or_insert(e) != e {
                    return false;
                }
            }
        }

        // Exported from a module: callers may be anywhere.
        let private = seen.is_none_or(|e| {
            let ent = compiler.entity(e);
            ent.file_private || matches!(ent.kind, EntityKind::Local { .. })
        });

        if !in_main && !private {
            return false;
        }
    }

    // Every mention is a call, and there is at least one.
    let mut calls = 0;

    for &id in &*ids {
        for use_ in cx.proc_mentions(id) {
            if !is_callee(cx, use_) {
                return false;
            }

            calls += 1;
        }
    }

    calls > 0
}

/// The name at `span` is called: a `(` is the next token. Read from the text after the name
/// rather than the tokens of its file: the callers are spread over the program's files, and
/// lexing those on every pass was most of a lint's time in a large program.
fn is_callee(cx: &Site, span: Span) -> bool {
    if span.file == cx.file {
        let next = cx.tokens.partition_point(|t| t.span.start < span.end);

        return matches!(
            cx.tokens.get(next).map(|t| &t.tok),
            Some(Tok::Punct(P::LParen))
        );
    }

    cx.compiler
        .src
        .sources
        .try_get(span.file)
        .and_then(|source| source.text.as_bytes().get(span.end as usize..))
        .is_some_and(|rest| rest.get(after_trivia(rest)) == Some(&b'('))
}

/// Where the first token of `text` starts: past whitespace (a no-break space too) and line and
/// nested block comments, as the lexer skips them.
fn after_trivia(text: &[u8]) -> usize {
    let mut at = 0;

    loop {
        match text.get(at..).unwrap_or_default() {
            [b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c, ..] => at += 1,
            [0xc2, 0xa0, ..] => at += 2,
            [b'/', b'/', rest @ ..] => {
                at += 2 + rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
            }
            [b'/', b'*', ..] => {
                let mut nesting = 0;

                loop {
                    match text.get(at..).unwrap_or_default() {
                        [] => return at,
                        [b'/', b'*', ..] => {
                            nesting += 1;
                            at += 2;
                        }
                        [b'*', b'/', ..] => {
                            nesting -= 1;
                            at += 2;

                            if nesting == 0 {
                                break;
                            }
                        }
                        _ => at += 1,
                    }
                }
            }
            _ => return at,
        }
    }
}

/// A procedure's parameter names in order (`""` for an unnamed one).
type Signature = Vec<String>;

/// The procedure definitions found in the files a module names, by file.
pub type Variants = Vec<(PathBuf, Defs)>;

/// Most files read for one compile.
const MAX_FILES: usize = 300;

/// Largest file parsed (bytes).
const MAX_FILE_SIZE: u64 = 1 << 20;

fn signature(header: &crate::ast::ProcHeader) -> Signature {
    header
        .params
        .iter()
        .map(|p| {
            p.name
                .map_or(String::new(), |n| n.name.as_str().to_string())
        })
        .collect()
}

/// Another definition of the procedure `name` takes the same parameter names in the same
/// order: a variant of it in the same file (`#if` branches the build did not select), declared
/// in the same procedure or none, or in a file this program does not load.
fn has_variant(cx: &Site, state: &State, own: &ProcSite, name: &str) -> bool {
    let sig = signature(own.header);
    let outer = enclosing(cx, own.header.span);
    let same_file = cx
        .procs_named(Sym::intern(name), own.header)
        .inspect(|_| crate::stats::VARIANT_PROBES.bump())
        .any(|q| signature(q.header) == sig && enclosing(cx, q.header.span) == outer);

    same_file || variant_in_unloaded_file(cx, state, name, &sig)
}

/// Files the module names but the build does not load define `name` with signature `sig`.
fn variant_in_unloaded_file(cx: &Site, state: &State, name: &str, sig: &Signature) -> bool {
    let Some(file) = cx.compiler.src.sources.try_get(cx.file) else {
        return false;
    };
    let Some(path) = file.path.as_file() else {
        return false;
    };
    let variants = state
        .variants
        .get_or_init(|| Rc::new(load_variants(&named_files(cx, state))));
    // Most names have no variant elsewhere: look for those (not this file itself, found by
    // its path as the compiler spelled it) before canonicalizing any path, a system call each
    // that costs more than the rest of the lint on a large file.
    let mut candidates = variants
        .iter()
        .filter(|(p, defs)| {
            p.as_path() != path && defs.get(name).is_some_and(|l| l.iter().any(|s| s == sig))
        })
        .peekable();

    if candidates.peek().is_none() {
        return false;
    }

    let own = canonical(state, path);
    let loaded = loaded_files(cx, state);

    candidates.any(|(p, _)| {
        let p = canonical(state, p);
        p != own && !loaded.contains(&p)
    })
}

/// The resolved paths of the files the program loads.
fn loaded_files<'s>(cx: &Site, state: &'s State) -> &'s crate::fxhash::HashSet<PathBuf> {
    state.loaded.get_or_init(|| {
        cx.compiler
            .src
            .files
            .iter()
            .filter_map(|f| Some(canonical(state, f.path.as_file()?)))
            .collect()
    })
}

/// The files that the files of this file's module name with `#load` or `#import,file`, that exist
/// and that the build does not load: the ones a branch the build did not select would load.
///
/// ```ignore
/// // main.jai: `#if OS == .WINDOWS { #load "windows.jai"; } else { #load "posix.jai"; }`
/// // building for Linux, `windows.jai` is named and not loaded.
/// ```
fn named_files(cx: &Site, state: &State) -> Vec<PathBuf> {
    let compiler = cx.compiler;
    let Some(module) = compiler
        .src
        .files
        .iter()
        .find(|f| f.id == cx.file)
        .map(|f| f.module)
    else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = Vec::new();

    for f in compiler.src.files.iter().filter(|f| f.module == module) {
        let Some(from) = f.path.as_file().and_then(Path::parent) else {
            continue;
        };
        let Some(source) = compiler.src.sources.try_get(f.id) else {
            continue;
        };

        for name in named_paths(&source.text) {
            let path = from.join(name);

            if path.is_file()
                && !out.contains(&path)
                && !loaded_files(cx, state).contains(&canonical(state, &path))
            {
                out.push(path);
            }
        }
    }

    out
}

/// The strings after each `#load` and `#import,file` in `text`, wherever they stand (a branch
/// the build skips is text too).
fn named_paths(text: &str) -> Vec<&str> {
    let mut out = Vec::new();

    for (at, _) in text.match_indices('#') {
        let rest = &text[at + 1..];
        let Some(rest) = rest
            .strip_prefix("load")
            .or_else(|| rest.strip_prefix("import,file"))
        else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('"') else {
            continue;
        };

        if let Some(end) = rest.find(['"', '\n']) {
            out.push(&rest[..end]);
        }
    }

    out
}

/// `path` with symlinks resolved, remembered for the run: a program names hundreds of files
/// and this runs for each procedure with an unused parameter, so asking the file system each
/// time was most of a lint. Only paths that resolved are kept.
fn canonical(state: &State, path: &Path) -> PathBuf {
    state
        .canon
        .canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
}


/// The definitions in `files`, but for those larger than [`MAX_FILE_SIZE`].
pub fn load_variants(files: &[PathBuf]) -> Variants {
    files
        .iter()
        .take(MAX_FILES)
        .filter(|p| p.metadata().is_ok_and(|m| m.len() <= MAX_FILE_SIZE))
        .filter_map(|p| Some((p.clone(), file_defs(p).filter(|d| !d.is_empty())?)))
        .collect()
}

/// The procedures a file defines, by name.
type Defs = Rc<HashMap<String, Vec<Signature>>>;

thread_local! {
    /// Definitions of the files read lately, with the modification time and size they had. A
    /// language server lints after every edit, and the files around the edited one do not
    /// change between edits: parsing them each time was a quarter of a lint of a large program.
    static DEFS: RefCell<HashMap<PathBuf, (std::time::SystemTime, u64, Defs)>> =
        RefCell::new(HashMap::default());
}

/// The most files remembered.
const DEFS_KEPT: usize = 2000;

/// The definitions in the file at `path`, parsed again only when it changed on disk.
fn file_defs(path: &Path) -> Option<Defs> {
    let meta = std::fs::metadata(path).ok()?;
    let stamp = meta.modified().ok();

    if let Some(stamp) = stamp
        && let Some(found) = DEFS.with(|d| {
            d.borrow()
                .get(path)
                .filter(|(t, len, _)| *t == stamp && *len == meta.len())
                .map(|(_, _, defs)| defs.clone())
        })
    {
        return Some(found);
    }

    let text = std::fs::read_to_string(path).ok()?;
    let ast = crate::parser::parse_file(crate::source::FileId(u32::MAX), &text).ok()?;
    let mut found = HashMap::default();

    top_level(&ast.stmts, &mut found);
    let defs = Defs::new(found);

    if let Some(stamp) = stamp {
        DEFS.with(|d| {
            let mut d = d.borrow_mut();

            if d.len() >= DEFS_KEPT {
                d.clear();
            }

            d.insert(path.to_path_buf(), (stamp, meta.len(), defs.clone()));
        });
    }

    Some(defs)
}

/// The procedures declared under `list`: at file scope, inside `#if` branches and blocks, and
/// nested in other procedures (`wt_idx` inside a platform's `read_hidden_weights`).
fn top_level(list: &[crate::ast::Stmt], defs: &mut HashMap<String, Vec<Signature>>) {
    use crate::ast::{ExprKind as E, StmtKind as S};
    crate::ast::walk::walk(list, &mut |node, _| {
        match node {
            Node::Stmt(s) => {
                if let S::Decl(d) = &s.kind
                    && let (Some(n), Some(v)) = (d.names.first(), d.value.get())
                    && let E::Proc(lit) = &v.kind
                {
                    defs.entry(n.name.as_str().to_string())
                        .or_default()
                        .push(signature(&lit.header));
                }
            }
            Node::Expr(x) => {
                if let E::Proc(lit) = &x.kind
                    && let Some(body) = lit.body()
                {
                    top_level(&body.stmts, defs);
                }
            }
        }

        true
    });
}

/// Some note is one a metaprogram may look for; `@jailint_allow(...)` is for this linter.
fn read_by_tools(notes: &[crate::ast::Note]) -> bool {
    notes.iter().any(|n| !n.text.starts_with("jailint_allow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_token_is_found_past_comments() {
        let next = |text: &str| {
            text.as_bytes()[after_trivia(text.as_bytes())..]
                .first()
                .copied()
        };

        assert_eq!(next(" \t\u{b}\n(x)"), Some(b'('));
        assert_eq!(
            next("\u{a0}// call\n /* a /* nested */ one */ (x)"),
            Some(b'(')
        );
        assert_eq!(next(" /* unclosed"), None);
        assert_eq!(next(" + f(x)"), Some(b'+'));
    }
}
