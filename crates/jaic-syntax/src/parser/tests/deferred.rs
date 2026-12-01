//! Procedure bodies parsed on first use (`parse_file_for_target`).
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::{PlatformTarget, parse_file_for_target, parse_library_file};
use crate::ast::{ExprKind, ProcLit, StmtKind};
use crate::source::FileId;

const TARGET: PlatformTarget = PlatformTarget {
    os: "LINUX",
    cpu: "X64",
};

fn procs(file: &crate::ast::File) -> Vec<Arc<ProcLit>> {
    file.stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Decl(decl) => match decl.value.as_ref().map(|v| &v.kind) {
                Some(ExprKind::Proc(lit)) => Some(lit.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn a_body_is_parsed_when_first_read() {
    let src = "used :: () -> int { return 1 + 2; }\nunused :: () { this is not ( parsed }\n";
    let file = parse_file_for_target(FileId(3), &src.into(), TARGET).expect("parses");
    let [used, unused] = procs(&file).try_into().unwrap();

    assert!(used.body_pending() && unused.body_pending());
    assert_eq!(
        unused.body_span().map(|s| (s.start, s.end)),
        Some((
            src.find("{ this").unwrap() as u32,
            src.rfind('}').unwrap() as u32 + 1
        ))
    );
    assert_eq!(used.body().unwrap().stmts.len(), 1);
    assert!(!used.body_pending());
    assert!(unused.body_pending());
    assert_eq!(used.body().unwrap().span.file, FileId(3));
    assert!(used.body_findings().error.is_none());
}

#[test]
fn a_syntax_error_in_a_deferred_body_is_found_when_it_is_read() {
    let src = "f :: () { x := ; }";
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("header parses");
    let [lit] = procs(&file).try_into().unwrap();

    assert!(lit.body().unwrap().stmts.is_empty());
    assert!(lit.body_findings().error.is_some());
    assert!(super::super::parse_file(FileId(0), src).is_err());
}

#[test]
fn a_body_that_imports_is_parsed_with_its_file() {
    let src = "f :: () { #import \"Basic\"; g :: () { h(); } }";
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("parses");
    let [lit] = procs(&file).try_into().unwrap();

    assert!(!lit.body_pending());
}

#[test]
fn a_relocated_deferred_body_names_the_new_file() {
    let src = "f :: () { g(); }";
    let placeholder = crate::ast::relocate::PLACEHOLDER_FILE;
    let mut file = parse_file_for_target(placeholder, &src.into(), TARGET).expect("parses");

    crate::ast::relocate::relocate(&mut file, FileId(7));
    let [lit] = procs(&file).try_into().unwrap();

    assert!(lit.body_pending());
    assert_eq!(lit.body_span().unwrap().file, FileId(7));
    assert_eq!(lit.body().unwrap().stmts[0].span.file, FileId(7));
}

/// The tree printed with its `AstId`s, which count up in creation order, left out.
fn shape(file: &crate::ast::File) -> String {
    let text = format!("{file:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();

    while let Some(at) = rest.find("AstId(") {
        let after = &rest[at + "AstId(".len()..];
        let close = after.find(')').unwrap();

        out.push_str(&rest[..at]);
        out.push_str("AstId");
        rest = &after[close + 1..];
    }

    out.push_str(rest);
    out
}

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();

    entries.sort_by_key(std::fs::DirEntry::path);

    for entry in entries {
        let path = entry.path();

        if path.is_dir() {
            jai_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "jai") {
            out.push(path);
        }
    }
}

/// Every standard library file reads the same with its bodies parsed on first use as parsed
/// with the file, for each platform: the same tree and the same lenient constructs, none of
/// them inside a deferred body.
#[test]
fn deferred_bodies_of_the_standard_library_match_a_full_parse() {
    let stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut files = Vec::new();

    jai_files(&stdlib, &mut files);
    assert!(files.len() > 100, "found the standard library");

    let targets = [
        ("LINUX", "X64"),
        ("MACOS", "ARM64"),
        ("WINDOWS", "X64"),
        ("WASM", "CUSTOM"),
    ];
    let mut compared = 0;

    for path in &files {
        let text: Arc<str> = std::fs::read_to_string(path).unwrap().into();

        for (os, cpu) in targets {
            let target = PlatformTarget {
                os,
                cpu,
            };
            let Ok(full) = parse_library_file(FileId(1), &text, target, false) else {
                continue;
            };
            let deferred = parse_library_file(FileId(1), &text, target, true)
                .unwrap_or_else(|e| panic!("{}: {}", path.display(), e.message));

            assert_eq!(full.lenient, deferred.lenient, "{}", path.display());
            assert!(
                shape(&full) == shape(&deferred),
                "{} ({os}, {cpu}) reads differently with deferred bodies",
                path.display()
            );
            compared += 1;
        }
    }

    assert!(compared > 400, "compared {compared} parses");
}
