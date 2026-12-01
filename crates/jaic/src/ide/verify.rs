//! A digest of what an editor analysis recorded and answers, for comparing two analyses of the
//! same text: one reached by patching or reusing an earlier compile, and one from scratch.
//! Everything is written as what it names and sorted, so the order facts were recorded in and
//! the numbers ids happened to get do not count; only what an editor can observe does.
//!
//! ```ignore
//! let fresh = verify::digest(&mut compiler, &naming, errors, &[file]);
//! assert_eq!(patched, fresh);
//! ```
use std::fmt::Write;
use std::path::PathBuf;

use crate::fxhash::HashMap;
use crate::sema::Compiler;
use crate::sema::scope::{EntityId, ScopeId};
use crate::sema::value::ProcId;
use crate::source::{FileId, Span};
use crate::types::{StructId, TypeId};

/// How locations are written. Library code (under `library`) is named by its file alone, so a
/// digest does not move when the library is edited; every other path is written relative to `root`.
#[derive(Clone, Debug, Default)]
pub struct Naming {
    pub root: PathBuf,
    pub library: Option<PathBuf>,
    /// Write a place as the line and column the editor shows (`file:3:5..3:9`) instead of byte
    /// offsets, so a compile that replaced a body (`Compiler::ide_replace_body`) and one of the
    /// edited text compare equal.
    pub placed: bool,
}

/// What a compile recorded and answers: the sorted lines of each section of facts, and the
/// hover and definition answers at every name of the asked files. Compare with `==`; `diff`
/// says where two differ.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Digest {
    pub sections: Vec<(String, Vec<String>)>,
}

impl Digest {
    /// The first section whose lines differ from `other`'s, with a few of the lines that are in
    /// only one of them; empty when they are equal.
    pub fn diff(&self, other: &Self) -> String {
        let mut out = String::new();

        for (name, lines) in &self.sections {
            let theirs: &[String] = other
                .sections
                .iter()
                .find(|(n, _)| n == name)
                .map_or(&[], |(_, l)| l);

            if lines == theirs {
                continue;
            }

            let only = |a: &[String], b: &[String]| -> Vec<String> {
                a.iter()
                    .filter(|l| !b.contains(l))
                    .take(6)
                    .cloned()
                    .collect()
            };

            let _ = writeln!(
                out,
                "section `{name}`:\n  only in the first: {:#?}\n  only in the second: {:#?}",
                only(lines, theirs),
                only(theirs, lines)
            );
        }

        out
    }

    /// The digest as the lines of a snapshot.
    pub fn render(&self) -> String {
        let mut out = String::new();

        for (name, lines) in &self.sections {
            let _ = writeln!(out, "## {name} ({})", lines.len());

            for line in lines {
                let _ = writeln!(out, "{line}");
            }
        }

        out
    }
}

/// The digest of `compiler`'s facts (and the `errors` it is given, which the caller collected)
/// and of the hover and definition answers at every reference recorded in `files`.
pub fn digest(
    compiler: &mut Compiler,
    naming: &Naming,
    errors: Vec<String>,
    files: &[FileId],
) -> Digest {
    let mut digest = facts_digest(compiler, naming, errors);
    let hovers = answers(compiler, naming, files);

    digest.sections.extend(hovers);
    digest
}

/// The hover and definition answers at the start of every distinct reference in `files`.
fn answers(c: &mut Compiler, naming: &Naming, files: &[FileId]) -> Vec<(String, Vec<String>)> {
    let mut starts: Vec<(FileId, u32)> =
        c.ed.facts()
            .map(|ide| {
                ide.refs
                    .iter()
                    .filter(|r| files.contains(&r.span.file))
                    .map(|r| (r.span.file, r.span.start))
                    .collect()
            })
            .unwrap_or_default();

    starts.sort_unstable_by_key(|&(f, s)| (f.0, s));
    starts.dedup();
    let scopes = scope_spans(c);
    let (mut hovers, mut definitions) = (Vec::new(), Vec::new());

    for (file, at) in starts {
        let place = format!("{}:{at}", file_name(c, naming, file));

        if let Some(h) = c.ide_hover(file, at) {
            let line = format!(
                "{place} {}..{} {:?} {}",
                h.span.start, h.span.end, h.layout, h.text
            );

            hovers.push(symbolic(c, naming, &scopes, &line));
        }

        let spans: Vec<String> = c
            .ide_definition(file, at)
            .into_iter()
            .map(|s| span_name(c, naming, s))
            .collect();

        if !spans.is_empty() {
            definitions.push(format!("{place} {}", spans.join(" ")));
        }
    }

    vec![
        ("hovers".into(), hovers),
        ("definitions".into(), definitions),
    ]
}

fn scope_spans(c: &Compiler) -> HashMap<ScopeId, Span> {
    c.ed.facts()
        .map(|ide| ide.scopes.iter().map(|(s, id)| (*id, *s)).collect())
        .unwrap_or_default()
}

/// The spans written out in `line` (`Span { file: FileId(n), start: a, end: b }`), as the place
/// `span_name` gives them.
fn placed_spans(c: &Compiler, naming: &Naming, line: &str) -> String {
    const OPEN: &str = "Span { file: FileId(";

    let number = |text: &str| -> Option<(u32, usize)> {
        let len = text
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(text.len());

        Some((text[..len].parse().ok()?, len))
    };
    let mut out = String::new();
    let mut rest = line;

    while let Some(at) = rest.find(OPEN) {
        let after = &rest[at + OPEN.len()..];
        let span = number(after).and_then(|(file, len)| {
            let after = after[len..].strip_prefix("), start: ")?;
            let (start, len) = number(after)?;
            let after = after[len..].strip_prefix(", end: ")?;
            let (end, len) = number(after)?;
            let after = after[len..].strip_prefix(" }")?;

            Some((
                Span {
                    file: FileId(file),
                    start,
                    end,
                },
                after,
            ))
        });

        let Some((span, after)) = span else {
            out.push_str(&rest[..at + OPEN.len()]);
            rest = after;

            continue;
        };

        out.push_str(&rest[..at]);
        out.push_str(&format!("Span {{ {} }}", span_name(c, naming, span)));
        rest = after;
    }

    out.push_str(rest);
    out
}

/// `FileId(n)`, `EntityId(n)` and the other numbered ids in `line`, as what they name.
fn symbolic(c: &Compiler, naming: &Naming, scopes: &HashMap<ScopeId, Span>, line: &str) -> String {
    let placed;
    let line = if naming.placed {
        placed = placed_spans(c, naming, line);
        &placed
    } else {
        line
    };

    const IDS: [&str; 6] = [
        "FileId", "EntityId", "ProcId", "TypeId", "ScopeId", "StructId",
    ];

    let mut out = String::new();
    let mut rest = line;

    while let Some((at, kind)) = IDS
        .iter()
        .filter_map(|kind| {
            rest.match_indices(&format!("{kind}("))
                .find(|(i, _)| !rest[..*i].ends_with(|ch: char| ch.is_alphanumeric()))
                .map(|(i, _)| (i, *kind))
        })
        .min()
    {
        let digits = &rest[at + kind.len() + 1..];
        let len = digits
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(digits.len());

        if len == 0 || !digits[len..].starts_with(')') {
            out.push_str(&rest[..=at + kind.len()]);
            rest = digits;

            continue;
        }

        let n: u32 = digits[..len].parse().unwrap();

        out.push_str(&rest[..at]);
        out.push_str(&match kind {
            "FileId" => file_name(c, naming, FileId(n)),
            "EntityId" => {
                let e = c.entity(EntityId(n));

                format!(
                    "E({}@{})",
                    e.name.to_string().escape_debug(),
                    at_span(c, naming, e.span)
                )
            }
            "ProcId" => {
                let p = c.proc(ProcId(n));

                format!(
                    "P({}@{})",
                    p.name.to_string().escape_debug(),
                    proc_at(c, naming, ProcId(n))
                )
            }
            "TypeId" => format!("T({})", c.ty.types.name(TypeId(n))),
            "ScopeId" => scopes.get(&ScopeId(n)).map_or_else(
                || format!("S({:?})", c.scope(ScopeId(n)).kind),
                |s| format!("S({})", span_name(c, naming, *s)),
            ),
            _ => {
                let s = c.ty.types.struct_info(StructId(n));

                format!(
                    "St({}@{})",
                    s.name.to_string().escape_debug(),
                    at_span(c, naming, s.span)
                )
            }
        });
        rest = &digits[len + 1..];
    }

    out.push_str(rest);
    out
}

/// A file as its path under `naming.root`.
fn file_name(c: &Compiler, naming: &Naming, f: FileId) -> String {
    match c.src.sources.try_get(f).and_then(|s| s.path.as_file()) {
        Some(path) => path
            .strip_prefix(&naming.root)
            .unwrap_or(path)
            .display()
            .to_string(),
        None => "virtual".into(),
    }
}

/// Whether `f` is a library file: where something sits in one moves whenever the library is
/// edited, so digests pin it no further than the file.
fn is_library(c: &Compiler, naming: &Naming, f: FileId) -> bool {
    naming.library.as_ref().is_some_and(|library| {
        c.src
            .sources
            .try_get(f)
            .and_then(|s| s.path.as_file())
            .is_some_and(|p| p.starts_with(library))
    })
}

/// Where a procedure is declared. A library one is its file and, when the file declares other
/// procedures of that name, `#n`: its rank among them by position, so an overload set stays
/// distinguishable (and in a stable order) without pinning any offset.
fn proc_at(c: &Compiler, naming: &Naming, id: ProcId) -> String {
    let p = c.proc(id);

    if p.span == Span::NONE || !is_library(c, naming, p.span.file) {
        return at_span(c, naming, p.span);
    }

    let mut starts: Vec<u32> = (0..c.pr.procs.len() as u32)
        .map(|i| c.proc(ProcId(i)))
        .filter(|q| q.name == p.name && q.span.file == p.span.file)
        .map(|q| q.span.start)
        .collect();

    starts.sort_unstable();
    starts.dedup();
    let file = file_name(c, naming, p.span.file);

    if starts.len() < 2 {
        return file;
    }

    let rank = starts.iter().position(|&s| s == p.span.start).unwrap() + 1;
    format!("{file}#{rank}")
}

fn span_name(c: &Compiler, naming: &Naming, s: Span) -> String {
    if s == Span::NONE {
        return "-".into();
    }

    if is_library(c, naming, s.file) {
        return file_name(c, naming, s.file);
    }

    if naming.placed {
        let (from, to) = (
            c.src.sources.real_line_col(s.file, s.start),
            c.src.sources.real_line_col(s.file, s.end),
        );

        return format!(
            "{}:{}:{}..{}:{}",
            file_name(c, naming, s.file),
            from.0,
            from.1,
            to.0,
            to.1
        );
    }

    format!("{}:{}..{}", file_name(c, naming, s.file), s.start, s.end)
}

fn at_span(c: &Compiler, naming: &Naming, s: Span) -> String {
    if s == Span::NONE {
        return "-".into();
    }

    if is_library(c, naming, s.file) {
        return file_name(c, naming, s.file);
    }

    if naming.placed {
        let (line, col) = c.src.sources.real_line_col(s.file, s.start);

        return format!("{}:{line}:{col}", file_name(c, naming, s.file));
    }

    format!("{}:{}", file_name(c, naming, s.file), s.start)
}

/// The sections of the facts several checks add to: sets and per-name folds.
fn accumulator_sections<'a>(
    c: &Compiler,
    naming: &Naming,
    ide: &'a crate::ide::IdeFacts,
) -> Vec<(&'a str, Vec<String>)> {
    let span = |s: &Span| span_name(c, naming, *s);
    let ty = |t: &TypeId| c.ty.types.name(*t);

    vec![
        (
            "expanded_macros",
            ide.expanded_macros
                .iter()
                .map(|p| format!("{p:?}"))
                .collect(),
        ),
        (
            "macro_returners",
            ide.macro_returners
                .iter()
                .map(|p| format!("{p:?}"))
                .collect(),
        ),
        (
            "selected_polymorphs",
            ide.selected_polymorphs
                .iter()
                .map(|p| format!("{p:?}"))
                .collect(),
        ),
        (
            "assigned",
            ide.assigned_sites()
                .map(|(e, spans)| {
                    let mut spans: Vec<String> = spans.iter().map(span).collect();

                    spans.sort_unstable();
                    format!("{e:?} {}", spans.join(","))
                })
                .collect(),
        ),
        (
            "type_names",
            ide.type_names
                .keys()
                .filter_map(|s| ide.type_name(*s).map(|e| (s, e)))
                .map(|(s, e)| format!("{} {e:?}", span(s)))
                .collect(),
        ),
        ("param_names", ide.param_names.iter().map(span).collect()),
        (
            "failed_runs",
            ide.failed_run_sites()
                .map(|(s, t)| format!("{} {}", span(&s), ty(&t)))
                .collect(),
        ),
        (
            "insert_sources",
            ide.insert_source_list()
                .map(|(s, (at, text))| format!("{} {} {text:?}", span(&s), span(at)))
                .collect(),
        ),
        ("stand_ins", ide.stand_ins.iter().map(&ty).collect()),
        (
            "stand_in_members",
            ide.stand_in_members
                .keys()
                .filter_map(|&(b, n)| ide.stand_in_member(b, n).map(|t| (b, n, t)))
                .map(|(b, n, t)| format!("{} {} {}", ty(&b), n.as_str(), ty(&t)))
                .collect(),
        ),
        (
            "sketch_signatures",
            ide.sketch_signatures
                .iter()
                .map(|p| format!("{p:?}"))
                .collect(),
        ),
        (
            "interpolations",
            ide.interpolations()
                .iter()
                .map(|i| format!("{} {:?}", span(&i.string), i.mode))
                .collect(),
        ),
        (
            "note_readers",
            ide.note_readers()
                .map(|r| format!("{:?} {} {}", r.note, r.path, r.offset))
                .collect(),
        ),
        (
            "lifetime_bodies",
            ide.lifetime_bodies
                .values()
                .map(|b| {
                    format!(
                        "{:?} blocks={} places={} aliases={} ranges={} comparisons={} casts={} globals={} owners={} context={}",
                        b.procedure,
                        b.blocks.len(),
                        b.stack_places.len(),
                        b.slot_aliases.len(),
                        b.source_ranges.len(),
                        b.comparisons.len(),
                        b.address_casts.len(),
                        b.globals.len(),
                        b.macro_owners.len(),
                        b.context_types.len()
                    )
                })
                .collect(),
        ),
        (
            "addr_taken",
            ide.addr_taken.iter().map(|e| format!("{e:?}")).collect(),
        ),
    ]
}

/// The sorted facts `compiler` recorded, and the `errors` given.
pub fn facts_digest(c: &Compiler, naming: &Naming, errors: Vec<String>) -> Digest {
    let Some(ide) = c.ed.facts() else {
        return Digest::default();
    };
    let scopes = scope_spans(c);
    let span = |s: &Span| span_name(c, naming, *s);
    let ty = |t: &TypeId| c.ty.types.name(*t);
    let opt_ty = |t: &Option<TypeId>| t.as_ref().map_or("-".into(), ty);
    let mut sections: Vec<(&str, Vec<String>)> = vec![
        ("errors", errors),
        (
            "refs",
            ide.refs
                .iter()
                .map(|r| {
                    format!(
                        "{} {:?} {} decl={}",
                        span(&r.span),
                        r.what,
                        ty(&r.ty),
                        r.decl
                    )
                })
                .collect(),
        ),
        (
            "scopes",
            ide.scopes
                .iter()
                .map(|(s, id)| format!("{} {id:?}", span(s)))
                .collect(),
        ),
        (
            "calls",
            ide.calls().map(|call| format!("{call:?}")).collect(),
        ),
        (
            "expansions",
            ide.expansions().iter().map(|e| format!("{e:?}")).collect(),
        ),
        ("skipped", ide.skipped.iter().map(span).collect()),
        (
            "static_branches",
            ide.branch_sites()
                .map(|(s, ran)| format!("{} {ran}", span(&s)))
                .collect(),
        ),
        (
            "body_evals",
            ide.eval_sites()
                .map(|(s, n)| format!("{} {n}", span(&s)))
                .collect(),
        ),
        (
            "dead_runs",
            ide.dead_run_sites()
                .map(|((body, run), n)| format!("{} {} {n}", span(&body), span(&run)))
                .collect(),
        ),
        (
            "exprs",
            ide.expr_spans()
                .filter_map(|s| ide.expr(s).map(|e| (s, e)))
                .map(|(s, e)| {
                    format!(
                        "{} {} {} {}",
                        span(&s),
                        ty(&e.ty),
                        e.constant,
                        e.conflicting
                    )
                })
                .collect(),
        ),
        (
            "casts",
            ide.cast_spans()
                .filter_map(|s| ide.cast(s).map(|e| (s, e)))
                .map(|(s, e)| {
                    let (target, from) = (ty(&e.target), ty(&e.from));
                    format!(
                        "{} {target} {from} {} {}",
                        span(&s),
                        e.from_constant,
                        e.conflicting
                    )
                })
                .collect(),
        ),
        // Entities of the recorded files that something used (the library's are not listed).
        (
            "used",
            ide.used
                .iter()
                .filter(|&&e| {
                    ide.refs
                        .iter()
                        .any(|r| r.decl && matches!(r.what, super::IdeWhat::Entity(d) if d == e))
                })
                .map(|e| format!("{e:?}"))
                .collect(),
        ),
        (
            "used_imports",
            ide.used_imports.iter().map(|u| format!("{u:?}")).collect(),
        ),
        (
            "receivers",
            ide.receiver_spans()
                .filter_map(|s| ide.receiver(s).map(|t| (s, t)))
                .map(|(s, t)| format!("{} {}", span(&s), opt_ty(&t)))
                .collect(),
        ),
        (
            "instances",
            ide.instance_spans()
                .filter_map(|s| ide.instance(s).map(|t| (s, t)))
                .map(|(s, t)| format!("{} {}", span(&s), opt_ty(&t)))
                .collect(),
        ),
        (
            "fields",
            ide.field_sites()
                .map(|(s, f)| format!("{} {f:?}", span(&s)))
                .collect(),
        ),
        (
            "member_uses",
            ide.member_uses
                .iter()
                .map(|(a, b)| format!("{} {}", span(a), span(b)))
                .collect(),
        ),
        ("refused", ide.refused.iter().map(span).collect()),
        (
            "receiver_sets",
            ide.receiver_sets
                .keys()
                .filter_map(|s| ide.receiver_set(*s).map(|r| (s, r)))
                .map(|(s, r)| format!("{} {r:?}", span(s)))
                .collect(),
        ),
        (
            "callees",
            ide.callee_sites()
                .map(|(s, p)| format!("{} {p:?}", span(&s)))
                .collect(),
        ),
        (
            "for_expansions",
            ide.for_expansion_sites()
                .map(|(s, p)| format!("{} {p:?}", span(&s)))
                .collect(),
        ),
        (
            "implicit_loop_names",
            ide.implicit_loop_sites()
                .map(|(s, n)| format!("{} {n:?}", span(&s)))
                .collect(),
        ),
        (
            "ainfo",
            ide.ainfo_sites()
                .map(|(s, a)| format!("{} {a:?}", span(&s)))
                .collect(),
        ),
    ];

    sections.extend(accumulator_sections(c, naming, ide));

    Digest {
        sections: sections
            .iter_mut()
            .map(|(name, lines)| {
                for line in lines.iter_mut() {
                    *line = symbolic(c, naming, &scopes, line);
                }

                lines.sort_unstable();
                lines.dedup();
                ((*name).to_owned(), std::mem::take(lines))
            })
            .collect(),
    }
}
