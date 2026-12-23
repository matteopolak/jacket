//! `unused_import`: an `#import` that nothing in its scope uses.
//!
//! An unused import costs compile time (the module is loaded and checked) and suggests a
//! dependency that is not there.
//!
//! An import counts as used when the compiler found any name through it while checking
//! (name lookups record which import answered, so operators and `for_expansion` count too),
//! or when any identifier in the files that can see the import is a name the module
//! exports (a guard for code the compiler did not check). A named import
//! (`M :: #import "X"`) is used when `M` is. Imports with module parameters, imports of
//! modules that act by being imported (`#program_export`, `#add_context`, a top-level
//! `#run`), and files with bodies the compiler could not check completely are not reported,
//! except for named imports.
use std::path::PathBuf;
use std::sync::Arc;

use crate::ast::{File, Import, ImportSource, Stmt, StmtKind as S};
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;
use crate::lexer::{Comment, Tok};
use crate::lints::{Edit, Fix};
use crate::meaning::{Finding, Recorded, Site, State};
use crate::project::{self, LinkSource};
use crate::sema::scope::{EntityKind, Found};
use crate::sema::{Compiler, ModuleId, ScopeId};
use crate::source::{FileId, Span};

/// An import found unused, before the rule decides whether to report it.
pub struct Unused {
    span: Span,
    text: String,
    /// `M :: #import`: reported even where bodies did not check.
    named: bool,
}

/// What is learned about a module once in a pass and reused for each of its files.
#[derive(Default)]
pub struct ModuleFacts {
    identifiers: HashMap<ModuleId, Arc<HashMap<Sym, usize>>>,
    acting: HashMap<ModuleId, bool>,
    pub kept: Kept,
}

impl ModuleFacts {
    /// For a pass that starts from what the last one `kept`.
    pub fn new(kept: Kept) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }
}

/// What passes over a compile keep for the next: what each file writes, and how often each
/// module's files write each identifier. A pass lexes only the files whose text changed, and
/// counts again only theirs.
#[derive(Default)]
pub struct Kept {
    /// Each file's facts and the text they are of: `None` when it does not lex.
    files: HashMap<FileId, (Arc<str>, Option<Arc<FileFacts>>)>,
    counted: HashMap<ModuleId, Counted>,
}

/// How often the files of a module write each identifier, and the facts counted.
struct Counted {
    files: HashMap<FileId, Option<Arc<FileFacts>>>,
    counts: Arc<HashMap<Sym, usize>>,
}

impl Kept {
    /// The facts of `file`, whose text is `text`: from `tokens`, when given, or lexed, unless
    /// kept for that text.
    fn facts(
        &mut self,
        file: FileId,
        text: &Arc<str>,
        tokens: Option<&crate::lexer::TokenList>,
    ) -> Option<Arc<FileFacts>> {
        if let Some((was, facts)) = self.files.get(&file)
            && Arc::ptr_eq(was, text)
        {
            return facts.clone();
        }

        let facts = match tokens {
            Some(tokens) => Some(Arc::new(FileFacts::of(tokens))),
            None => file_facts_of_text(text),
        };

        self.files.insert(file, (text.clone(), facts.clone()));
        facts
    }

    /// How often `files`, those of `module`, write each identifier: what was counted, with
    /// the files whose facts changed since counted again.
    fn counts(
        &mut self,
        module: ModuleId,
        files: &[(FileId, Option<Arc<FileFacts>>)],
    ) -> Arc<HashMap<Sym, usize>> {
        let same_files = |counted: &Counted| {
            counted.files.len() == files.len()
                && files.iter().all(|(id, _)| counted.files.contains_key(id))
        };
        let counted = match self.counted.get_mut(&module) {
            Some(counted) if same_files(counted) => counted,
            _ => {
                let counted = Counted {
                    files: HashMap::default(),
                    counts: Arc::default(),
                };

                self.counted.entry(module).insert_entry(counted).into_mut()
            }
        };

        for (id, now) in files {
            let was = counted.files.insert(*id, now.clone()).flatten();

            if same_facts(was.as_ref(), now.as_ref()) {
                continue;
            }

            let counts = Arc::make_mut(&mut counted.counts);

            for (n, count) in was.iter().flat_map(|f| &f.identifiers) {
                if let Some(c) = counts.get_mut(n) {
                    *c -= count;

                    if *c == 0 {
                        counts.remove(n);
                    }
                }
            }

            for (n, count) in now.iter().flat_map(|f| &f.identifiers) {
                *counts.entry(*n).or_insert(0) += count;
            }
        }

        // As counting every file again would.
        #[cfg(debug_assertions)]
        {
            let mut all = HashMap::<Sym, usize>::default();

            for (n, count) in files
                .iter()
                .flat_map(|(_, f)| f.iter())
                .flat_map(|f| &f.identifiers)
            {
                *all.entry(*n).or_insert(0) += count;
            }

            assert!(
                *counted.counts == all,
                "kept identifier counts differ from counting again"
            );
        }

        counted.counts.clone()
    }
}

/// Whether two files' facts are the same ones.
fn same_facts(a: Option<&Arc<FileFacts>>, b: Option<&Arc<FileFacts>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Find the unused imports of `file` (needs the compiler mutably: module lookups may load).
/// `complete` says the compile finished without errors. An unnamed import is judged only where
/// the rule could report it, or a `jailint` comment's staleness depends on it: the judgement
/// reads every file of the module.
pub fn prepare(
    compiler: &mut Compiler,
    cache: &mut ModuleFacts,
    file: FileId,
    ast: &File,
    (tokens, comments): (&crate::lexer::TokenList, &[Comment]),
    complete: bool,
) -> Vec<Unused> {
    let mut out = Vec::new();
    // Asked at most once, by the first import that no lookup went through.
    let mut unnamed_matter = None;
    let Some(info) = compiler.src.files.iter().find(|f| f.id == file) else {
        return out;
    };
    let (file_scope, module) = (info.scope, info.module);
    let module_scope = compiler.ns.modules[module.0 as usize].scope;
    let mut names: Option<Arc<HashMap<Sym, usize>>> = None;

    for s in &ast.stmts {
        let S::Import(imp) = &s.kind else {
            continue;
        };

        // The expression that holds an expression's import uses it, and removing the directive
        // from the middle of the expression would leave the rest of it behind.
        if !imp.params.is_empty()
            || !imp.flags.is_empty()
            || imp.using.is_some()
            || imp.is_expression()
        {
            continue;
        }

        let text = describe(imp);

        if let Some(name) = imp.name {
            let used = [file_scope, module_scope].iter().any(|&sc| {
                compiler.scope_names(sc, name.name).is_some_and(|ids| {
                    ids.iter().any(|&e| {
                        matches!(compiler.entity(e).kind, EntityKind::Import(_))
                            && compiler.is_used(e)
                    })
                })
            }) || tokens
                .iter()
                .any(|t| matches!(t.tok, Tok::Ident(n) if n == name.name) && t.span != name.span)
                || {
                    // Another file of the module (or one it `#load`s under an `#if`) may use it.
                    let names = names.get_or_insert_with(|| {
                        module_identifiers(compiler, cache, module, file, tokens)
                    });
                    names.get(&name.name).is_some_and(|&n| n > 1)
                };
            let declared = [file_scope, module_scope].iter().any(|&sc| {
                compiler.scope_names(sc, name.name).is_some_and(|ids| {
                    ids.iter()
                        .any(|&e| matches!(compiler.entity(e).kind, EntityKind::Import(_)))
                })
            });

            if declared && !used {
                out.push(Unused {
                    span: s.span,
                    text,
                    named: true,
                });
            }

            continue;
        }

        let Some((scope, index, m)) = entry(compiler, &[file_scope, module_scope], imp.span) else {
            continue;
        };

        if compiler
            .ed
            .facts()
            .is_some_and(|i| i.used_imports.contains(&(scope, index)))
            || compiler.has_marks() && compiler.marked_import_used(scope, index)
            || shares_a_used_import(compiler, &[file_scope, module_scope], m)
            || !*unnamed_matter.get_or_insert_with(|| {
                let text = &compiler.src.sources.get(file).text;

                text.contains("jailint")
                    || complete
                        && !crate::meaning::site::generated(text, tokens, comments)
                        && crate::meaning::site::all_bodies_clean(compiler, ast)
            })
            || acts_by_itself(compiler, cache, m)
        {
            continue;
        }

        let names =
            names.get_or_insert_with(|| module_identifiers(compiler, cache, module, file, tokens));
        let mut found = false;

        for &n in names.keys() {
            match compiler.module_lookup(m, n) {
                Ok(Found::Entities(ids)) if ids.is_empty() => {}
                Ok(_) => {
                    found = true;
                    break;
                }
                Err(_) => {}
            }
        }

        if !found {
            out.push(Unused {
                span: s.span,
                text,
                named: false,
            });
        }
    }

    out
}

fn describe(imp: &Import) -> String {
    match &imp.source {
        ImportSource::Module(m) => format!("\"{m}\""),
        ImportSource::File(f) => format!(",file \"{f}\""),
        ImportSource::Dir(d) => format!(",dir \"{d}\""),
        ImportSource::String(_) => ",string".into(),
    }
}

/// Another import of `m` that a lookup went through, in the scopes that see this one: a lookup
/// asks a module once, so the later of two imports of it is never the one that answered.
fn shares_a_used_import(compiler: &Compiler, scopes: &[ScopeId], m: ModuleId) -> bool {
    scopes.iter().any(|&sc| {
        compiler.scope(sc).imports.iter().any(|e| {
            e.module == Some(m) && matches!(e.filter, crate::ast::UsingFilter::None) && e.used.get()
        })
    })
}

/// The import entry written at `span`: its scope, index and loaded module.
fn entry(
    compiler: &Compiler,
    scopes: &[ScopeId],
    span: Span,
) -> Option<(ScopeId, usize, ModuleId)> {
    for &sc in scopes {
        for (i, e) in compiler.scope(sc).imports.iter().enumerate() {
            if e.import.span == span {
                return Some((sc, i, e.module?));
            }
        }
    }

    None
}

/// Importing the module does something whether or not one of its names is written: it adds
/// entry points (`#program_export`) or context members (`#add_context`, used as
/// `context.member`), or runs code (a top-level `#run`).
fn acts_by_itself(compiler: &Compiler, cache: &mut ModuleFacts, m: ModuleId) -> bool {
    if let Some(&acts) = cache.acting.get(&m) {
        return acts;
    }

    // The text first: lexing every file of a library module is the dearest thing this rule
    // does, and most files write none of these. A mention of the first two in a comment only
    // makes the rule hold back.
    let acts = compiler
        .src
        .files
        .iter()
        .filter(|f| f.module == m)
        .any(|f| {
            let text = &compiler.src.sources.get(f.id).text;

            text.contains("#program_export")
                || text.contains("#add_context")
                || text.contains("#run")
                    && crate::parser::parse_file(f.id, text)
                        .map_or(true, |ast| runs_at_top(&ast.stmts))
        });

    cache.acting.insert(m, acts);
    acts
}

/// A `#run` statement at file scope, in an `#if` too.
fn runs_at_top(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        S::Run(_) => true,
        S::Block(b) => runs_at_top(&b.stmts),
        S::StaticIf(i) => runs_at_top(&i.then_branch) || runs_at_top(&i.else_branch),
        _ => false,
    })
}

/// A file of a module, its path if it has one, and its facts if it lexes.
type Member<'a> = (FileId, Option<&'a std::path::Path>, Option<Arc<FileFacts>>);

/// How often each identifier is written in the files of `module`, including files they
/// `#load` that the compiler left out (an `#if` for another platform). `file`'s own tokens
/// are `tokens`, so that file is not lexed again. The same for every file of the module, so
/// it is worked out once a pass, for whichever file asks first.
fn module_identifiers(
    compiler: &Compiler,
    cache: &mut ModuleFacts,
    module: ModuleId,
    file: FileId,
    tokens: &crate::lexer::TokenList,
) -> Arc<HashMap<Sym, usize>> {
    if let Some(found) = cache.identifiers.get(&module) {
        return found.clone();
    }

    // Text a metaprogram adds (`add_build_string`) has no path, and counts like a file.
    let members: Vec<Member> = compiler
        .src
        .files
        .iter()
        .filter(|f| f.module == module)
        .map(|f| {
            let src = compiler.src.sources.get(f.id);
            let path = src.path.as_file();
            let kept = compiler.marked_lexed(f.id);
            let tokens = if f.id == file {
                Some(tokens)
            } else {
                kept.as_deref().map(|l| &l.tokens)
            };

            (f.id, path, cache.kept.facts(f.id, &src.text, tokens))
        })
        .collect();
    let facts: Vec<_> = members.iter().map(|(id, _, f)| (*id, f.clone())).collect();
    let mut out = cache.kept.counts(module, &facts);

    // The files the module's files `#load` that it does not hold: every file of the module
    // counts once, however it is reached.
    if members
        .iter()
        .flat_map(|(_, _, f)| f)
        .any(|f| !f.links.is_empty())
    {
        let mut seen: HashSet<PathBuf> = members
            .iter()
            .filter_map(|(_, path, _)| *path)
            .map(|path| crate::canonicalize(path).unwrap_or(path.to_path_buf()))
            .collect();
        let mut queue = Vec::new();

        for (_, path, facts) in &members {
            if let (Some(path), Some(facts)) = (path, facts) {
                follow(facts, path, &mut seen, &mut queue);
            }
        }

        while let Some((path, text)) = queue.pop() {
            let Some(facts) = file_facts_of_text(&text) else {
                continue;
            };

            let counts = Arc::make_mut(&mut out);

            for (n, count) in &facts.identifiers {
                *counts.entry(*n).or_insert(0) += count;
            }

            follow(&facts, &path, &mut seen, &mut queue);
        }
    }

    cache.identifiers.insert(module, out.clone());
    out
}

/// The identifiers a file writes (and how often) and the files it names with `#load`, from its
/// tokens alone,
/// and whether it exports program entry points.
struct FileFacts {
    identifiers: Vec<(Sym, usize)>,
    links: Vec<project::DirectiveLink>,
}

impl FileFacts {
    fn of(tokens: &crate::lexer::TokenList) -> Self {
        let mut counts: HashMap<Sym, usize> = HashMap::default();

        for t in tokens {
            if let Tok::Ident(n) = &t.tok {
                *counts.entry(*n).or_insert(0) += 1;
            }
        }

        let links = project::scan_directives(tokens, tokens.literals())
            .into_iter()
            .filter(|l| matches!(l.source, LinkSource::Load(_)))
            .collect();

        FileFacts {
            identifiers: counts.into_iter().collect(),
            links,
        }
    }
}

thread_local! {
    /// What the files lexed lately held, by hash of their text: the files a module `#load`s
    /// that the compiler left out, which a pass reads from disk again.
    static FILES: std::cell::RefCell<HashMap<(u64, usize), Arc<FileFacts>>> =
        std::cell::RefCell::new(HashMap::default());
}

/// The most files remembered.
const FILES_KEPT: usize = 256;

/// `FileFacts` of a file the compile did not read, which must lex: the words are counted in the
/// text where it names no file to `#load`, which is most of them, and nothing is lexed.
fn file_facts_of_text(text: &str) -> Option<Arc<FileFacts>> {
    if !text.contains("#load")
        && let Some(counts) = crate::lexer::identifier_counts(text)
    {
        return Some(Arc::new(FileFacts {
            identifiers: counts
                .into_iter()
                .map(|(word, n)| (Sym::intern(word), n))
                .collect(),
            links: Vec::new(),
        }));
    }

    file_facts(text)
}

/// `FileFacts` of `text`, which must lex.
fn file_facts(text: &str) -> Option<Arc<FileFacts>> {
    use std::hash::{Hash, Hasher};
    let mut h = crate::fxhash::FxHasher::default();

    text.hash(&mut h);
    let key = (h.finish(), text.len());

    if let Some(found) = FILES.with(|f| f.borrow().get(&key).cloned()) {
        return Some(found);
    }

    let tokens = crate::lexer::lex(FileId(0), text).ok()?;
    let facts = Arc::new(FileFacts::of(&tokens));

    FILES.with(|f| {
        let mut f = f.borrow_mut();

        if f.len() >= FILES_KEPT {
            f.clear();
        }

        f.insert(key, facts.clone());
    });
    Some(facts)
}

/// Queue the files a file (at `path`) `#load`s that are not `seen` yet.
fn follow(
    facts: &FileFacts,
    path: &std::path::Path,
    seen: &mut HashSet<PathBuf>,
    queue: &mut Vec<(PathBuf, String)>,
) {
    let mut links = facts.links.clone();

    project::resolve_targets(
        &mut links,
        path.parent().unwrap_or(std::path::Path::new("")),
    );

    for link in links {
        let Some(target) = link.target else {
            continue;
        };
        let key = crate::canonicalize(&target).unwrap_or(target.clone());

        if seen.insert(key)
            && let Ok(text) = std::fs::read_to_string(&target)
        {
            queue.push((target, text));
        }
    }
}

/// A compile that stopped early (a failed `#assert`, an error), or a polymorphic procedure
/// nothing calls, left code unchecked.
fn all_checked(cx: &Site) -> bool {
    cx.complete && crate::meaning::site::all_clean(&cx.procs)
}

/// Whether the rule keeps quiet about an import that looks unused, so that nothing can be said
/// about a suppression of it either.
pub fn held_back(cx: &Site) -> bool {
    !all_checked(cx) && cx.imports.iter().any(|u| !u.named)
}

pub fn check(cx: &Site, _state: &State, out: &mut Vec<Finding>) {
    // Generators import what their output might need.
    if cx.generated() {
        return;
    }

    let all_checked = all_checked(cx);

    for u in &cx.imports {
        if !u.named && !all_checked {
            continue;
        }

        let (a, b) = cx.statement_removal(u.span);

        out.push(Finding {
            start: u.span.start as usize,
            end: u.span.end as usize,
            message: format!("unused import {}", u.text),
            label: None,
            help: Some("remove it".into()),
            alternatives: Vec::new(),
            fix: Some(Fix {
                title: "remove the import".into(),
                edits: vec![Edit {
                    start: a,
                    end: b,
                    text: String::new(),
                }],
                machine_applicable: true,
            }),
        });
    }
}
