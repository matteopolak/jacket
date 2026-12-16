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
//! same file (the `#if` branch the build did not select) or in a `.jai` file the program does
//! not load: first the siblings in the file's directory, then the files of the directory above
//! and of its immediate subdirectories, parsed once per directory. Overload sets are skipped
//! by the compiler's own view of the scope.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jaic::ast::walk::Node;
use jaic::fxhash::HashMap;
use jaic::lexer::{P, Tok};
use jaic::sema::Compiler;
use jaic::sema::scope::EntityKind;
use jaic::source::FileId;

use crate::syntax::Recorded;
use crate::syntax::{Cx, ProcSite};
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "unused_parameter",
    category: crate::config::Category::Style,
    summary: "a parameter the procedure never uses",
    check,
    scope: super::Scope::File,
    fades: true,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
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

            if ents.iter().any(|&e| cx.compiler.is_used(e))
                || cx.mentions(name.name, h.span.start, p.body.span.end, name.span)
            {
                continue;
            }

            if *variant.get_or_insert_with(|| has_variant(cx, p, proc_name)) {
                break;
            }

            out.push(Finding {
                secondary: Vec::new(),
                start: name.span.start as usize,
                end: name.span.end as usize,
                message: format!("unused parameter `{}`", name.name),
                label: None,
                help: Some(
                    "start its name with `_` if the signature must stay, or remove it".into(),
                ),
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

fn eligible(cx: &Cx, p: &ProcSite) -> bool {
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
        let mut seen = Vec::new();

        for sc in [info.scope, file.scope, module_scope] {
            for &e in compiler
                .scope(sc)
                .names
                .get(&info.name)
                .into_iter()
                .flatten()
            {
                if !seen.contains(&e) {
                    seen.push(e);
                }
            }
        }

        // Overloads share a shape.
        if seen.len() > 1 {
            return false;
        }

        // Exported from a module: callers may be anywhere.
        let private = seen.iter().all(|&e| {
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
        for use_ in &*cx.compiler.ide_uses_of_proc(id) {
            if !is_callee(cx, *use_) {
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
fn is_callee(cx: &Cx, span: jaic::source::Span) -> bool {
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

/// The procedure definitions found in the `.jai` files around a directory, by file.
type Variants = Vec<(PathBuf, Defs)>;

/// Most files looked at for one directory.
const MAX_FILES: usize = 300;

/// Largest file parsed (bytes).
const MAX_FILE_SIZE: u64 = 1 << 20;

fn signature(header: &jaic::ast::ProcHeader) -> Signature {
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
/// order: a variant of it in the same file (`#if` branches the build did not select) or in a
/// file this program does not load.
fn has_variant(cx: &Cx, own: &ProcSite, name: &str) -> bool {
    let sig = signature(own.header);
    let same_file = cx.procs.iter().any(|q| {
        !std::ptr::eq(q.header, own.header)
            && q.decl
                .and_then(|d| d.names.first())
                .is_some_and(|n| n.name.as_str() == name)
            && signature(q.header) == sig
    });

    same_file || variant_in_unloaded_file(cx, name, &sig)
}

/// Files near this one that the program does not load define `name` with signature `sig`.
/// The candidates are the siblings in the file's directory, then the files of the directory
/// above and of its immediate subdirectories (`src/platform/macos.jai` and `windows.jai`, or
/// `utils/macos_window.jai` and `utils/win32_window.jai`). They are parsed once per directory.
fn variant_in_unloaded_file(cx: &Cx, name: &str, sig: &Signature) -> bool {
    let Some(file) = cx.compiler.src.sources.try_get(cx.file) else {
        return false;
    };
    let Some(path) = file.path.as_file() else {
        return false;
    };
    let Some(dir) = path.parent() else {
        return false;
    };
    let cached = cx.run.variants.borrow().get(dir).cloned();
    let variants = cached.unwrap_or_else(|| {
        let loaded = cx
            .compiler
            .src
            .files
            .iter()
            .filter_map(|f| f.path.as_file())
            .collect();
        let v = Rc::new(load_variants(dir, &loaded));

        cx.run
            .variants
            .borrow_mut()
            .insert(dir.to_path_buf(), v.clone());
        v
    });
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

    let own = canonical(cx, path);
    let loaded: Vec<PathBuf> = cx
        .compiler
        .src
        .files
        .iter()
        .filter_map(|f| Some(canonical(cx, f.path.as_file()?)))
        .collect();

    candidates.any(|(p, _)| {
        let p = canonical(cx, p);
        p != own && !loaded.contains(&p)
    })
}

/// `path` with symlinks resolved, remembered for the run: a program names hundreds of files
/// and this runs for each procedure with an unused parameter, so asking the file system each
/// time was most of a lint. Only paths that resolved are kept.
fn canonical(cx: &Cx, path: &Path) -> PathBuf {
    cx.run
        .canon
        .canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
}

/// What the rules remember across the files of one lint run. A run makes its own, so nothing
/// a rule learned about the file system outlives it (a file edited between runs is read anew).
#[derive(Default)]
pub(crate) struct RunState {
    /// What the rules that read lifetime CFGs found, by file.
    pub(super) cfg_findings: RefCell<HashMap<FileId, Rc<super::lifetime_cfg::Findings>>>,
    /// The lifetime summaries, shared with the other passes over the same compile.
    pub(super) lifetimes: super::lifetime_summary::ProgramSummaries,
    pub(crate) lifetime_entry_module: Option<jaic::sema::ModuleId>,
    pub(crate) lifetime_files: jaic::fxhash::HashSet<FileId>,
    /// The program's unreachable declarations (`unreachable_declaration`), worked out once for
    /// the compile; `None` inside when it did not finish cleanly.
    pub(crate) reach: std::cell::OnceCell<Option<super::unreachable_declaration::Reach>>,
    /// The definitions of the `.jai` files around a directory, by directory.
    variants: RefCell<HashMap<PathBuf, Rc<Variants>>>,
    /// Resolved paths.
    canon: jaic::paths::CanonCache,
}

impl RunState {
    pub(crate) fn new(
        lifetimes: super::lifetime_summary::ProgramSummaries,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Self {
        Self {
            lifetimes,
            lifetime_entry_module: entry_module,
            ..Self::default()
        }
    }

    /// Drop what this run worked out for `file`'s procedures, so a pass over it starts over.
    #[cfg(debug_assertions)]
    pub(crate) fn forget_file(&self, file: FileId) {
        self.cfg_findings.borrow_mut().remove(&file);
    }

    /// The version of the program's lifetime summaries, and whether the summary of a
    /// procedure, or with none any, changed since the summaries of a version
    /// (`Summaries::changed_since`).
    pub(crate) fn summary_changes(
        &self,
        compiler: &Compiler,
    ) -> (
        u64,
        impl Fn(Option<jaic::sema::ProcId>, u64) -> bool + use<>,
    ) {
        let summaries = self.summaries(compiler);

        (summaries.version, move |proc, version| {
            summaries.changed_since(proc, version)
        })
    }

    pub(super) fn summaries(&self, compiler: &Compiler) -> std::sync::Arc<super::lifetime_summary::Summaries> {
        self.lifetimes
            .get(compiler, &self.lifetime_files, self.lifetime_entry_module)
    }
}

/// The definitions in the files around `dir`, but for those at a path in `loaded` (as the
/// compiler spelled it): a file the program loads holds no variant, and a large program's own
/// files took a second to parse again on its first lint. One loaded under another spelling is
/// read, and `variant_in_unloaded_file` leaves it out by its resolved path.
fn load_variants(dir: &Path, loaded: &jaic::fxhash::HashSet<&Path>) -> Variants {
    let mut dirs = vec![dir.to_path_buf()];

    if let Some(up) = dir.parent() {
        dirs.push(up.to_path_buf());
        dirs.extend(jaic::paths::subdirs_of(up).into_iter().filter(|p| p != dir));
    }

    let mut out = Variants::new();
    let mut budget = MAX_FILES;

    for d in dirs {
        let files = jaic::paths::jai_files_in(&d).into_iter().filter(|p| {
            !loaded.contains(p.as_path())
                && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.ends_with(".fixed.jai"))
                && p.metadata().is_ok_and(|m| m.len() <= MAX_FILE_SIZE)
        });

        for f in files {
            if budget == 0 {
                return out;
            }

            budget -= 1;
            let Some(defs) = file_defs(&f) else {
                continue;
            };

            if !defs.is_empty() {
                out.push((f, defs));
            }
        }
    }

    out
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
    let ast = jaic::parser::parse_file(jaic::source::FileId(u32::MAX), &text).ok()?;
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
fn top_level(list: &[jaic::ast::Stmt], defs: &mut HashMap<String, Vec<Signature>>) {
    use jaic::ast::{ExprKind as E, StmtKind as S};
    jaic::ast::walk::walk(list, &mut |node, _| {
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
fn read_by_tools(notes: &[jaic::ast::Note]) -> bool {
    notes.iter().any(|n| !n.text.starts_with("jailint_allow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_the_program_loads_are_not_read_for_variants() {
        // A variant must be in a file the program does not load, so reading the loaded ones
        // (a large program's own siblings, parsed again on every lint) finds nothing it keeps.
        let root = test_support::TempDir::new("unused-parameter-variants");
        let dir = root.join("program");

        std::fs::create_dir(&dir).unwrap();
        let loaded = dir.join("loaded.jai");
        let other = dir.join("other.jai");

        std::fs::write(&loaded, "f :: (a: int) {}\n").unwrap();
        std::fs::write(&other, "f :: (a: int) {}\n").unwrap();

        let skip = jaic::fxhash::HashSet::from_iter([loaded.as_path()]);
        let found: Vec<PathBuf> = load_variants(&dir, &skip)
            .into_iter()
            .map(|(path, _)| path)
            .collect();

        assert_eq!(found, [other]);
    }

    #[test]
    fn the_next_token_is_found_past_comments() {
        let next = |text: &str| text.as_bytes()[after_trivia(text.as_bytes())..].first().copied();

        assert_eq!(next(" \t\u{b}\n(x)"), Some(b'('));
        assert_eq!(next("\u{a0}// call\n /* a /* nested */ one */ (x)"), Some(b'('));
        assert_eq!(next(" /* unclosed"), None);
        assert_eq!(next(" + f(x)"), Some(b'+'));
    }
}
