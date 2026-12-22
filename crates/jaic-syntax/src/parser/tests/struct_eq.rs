//! Structural equality of statements against the text of their debug printing.
//! Ours: `StructEq` and the text of `{:?}` with the file and node numbers taken out agree on
//! every top-level statement of the standard library, tests and examples, and on copies of each
//! with one letter or digit changed.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::{PlatformTarget, parse_decl_range, parse_library_file, same_shape as same};
use crate::ast::Stmt;
use crate::source::FileId;

/// Files and statements over these many bytes are left out, to keep a debug build quick.
const MAX_FILE: usize = 25_000;
const MAX_STATEMENT: u32 = 3_000;

const TARGET: PlatformTarget = PlatformTarget {
    os: "LINUX",
    cpu: "X64",
    architecture: "X64",
};

/// A tree's debug text with the numbers inside `FileId(..)` and `AstId(..)` taken out.
fn debug_text(tree: &dyn std::fmt::Debug) -> String {
    let text = format!("{tree:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();

    while let Some(at) = [rest.find("FileId("), rest.find("AstId(")]
        .into_iter()
        .flatten()
        .min()
    {
        let open = at + rest[at..].find('(').unwrap();
        let close = open + rest[open..].find(')').unwrap();

        out.push_str(&rest[..=open]);
        out.push(')');
        rest = &rest[close + 1..];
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

/// `text` with the letter or digit at `at` made another of its kind, the same length.
fn mutated(text: &str, at: usize) -> Option<String> {
    let byte = *text.as_bytes().get(at)?;
    let next = match byte {
        b'0'..=b'9' => b'0' + (byte - b'0' + 1) % 10,
        b'a'..=b'z' => b'a' + (byte - b'a' + 1) % 26,
        b'A'..=b'Z' => b'A' + (byte - b'A' + 1) % 26,
        _ => return None,
    };
    let mut bytes = text.as_bytes().to_vec();

    bytes[at] = next;
    String::from_utf8(bytes).ok()
}

/// What the two ways of comparing say of a pair; they must say the same.
fn agree(a: &Stmt, b: &Stmt, what: &dyn Fn() -> String, tally: &mut [usize; 2]) {
    let by_text = debug_text(a) == debug_text(b);

    assert_eq!(
        same(a, b),
        by_text,
        "{}\n{}\n{}",
        what(),
        debug_text(a),
        debug_text(b)
    );
    tally[usize::from(by_text)] += 1;
}

#[test]
fn struct_eq_agrees_with_the_debug_text_on_real_statements() {
    // Some statements nest deeply, and a debug build's frames are large.
    std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(agreement_on_real_statements)
        .unwrap()
        .join()
        .unwrap();
}

fn agreement_on_real_statements() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();

    // Miri compares the statements of one small file.
    if cfg!(miri) {
        files.push(root.join("stdlib/Bindings_Generator/tests/driven/bindings-literals.jai"));
    } else {
        for dir in ["stdlib", "tests", "examples"] {
            jai_files(&root.join(dir), &mut files);
        }
    }

    // [different, same]
    let mut tally = [0; 2];

    for (number, path) in files.iter().enumerate() {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };

        // The generated bindings are most of the text and only more of the same kinds of
        // statements; a debug build prints each of these trees several times.
        if source.len() > MAX_FILE {
            continue;
        }

        let text: Arc<str> = source.into();
        let Ok(full) = parse_library_file(FileId(1), &text, TARGET, false) else {
            continue;
        };
        let deferred = parse_library_file(FileId(2), &text, TARGET, true).unwrap();
        let mut start = 0;

        // Miri formats a tree's debug text thousands of times slower: it compares a few.
        let statements = if cfg!(miri) {
            2
        } else {
            usize::MAX
        };
        let pairs = full.stmts.iter().zip(&deferred.stmts).take(statements);

        for (index, (whole, lazy)) in pairs.enumerate() {
            // A statement of a few kilobytes has every kind of node a longer one has.
            if whole.span.end - whole.span.start > MAX_STATEMENT {
                continue;
            }

            let what = || format!("{}: statement {index}", path.display());
            let mut end = whole.span.end as usize;

            if text[end..].starts_with(';') {
                end += 1;
            }

            // The same text read with its bodies and values stepped over.
            agree(whole, lazy, &what, &mut tally);

            // Read again from its own range, as another file.
            let range = start..end;

            start = end;

            let Ok(again) = parse_decl_range(FileId(9), &text, range.clone(), Some(TARGET)) else {
                continue;
            };

            agree(whole, &again, &what, &mut tally);

            // The same text with one character changed in three places along the statement.
            for step in 0..3 {
                let at = range.start + (range.len() * (step * 2 + 1)) / 6 + number % 3;

                if at >= range.end {
                    continue;
                }

                let Some(other) = mutated(&text, at) else {
                    continue;
                };
                let other: Arc<str> = other.into();
                let Ok(changed) = parse_decl_range(FileId(9), &other, range.clone(), Some(TARGET))
                else {
                    continue;
                };

                agree(whole, &changed, &what, &mut tally);
            }
        }
    }

    let (same_least, different_least) = if cfg!(miri) {
        (0, 0)
    } else {
        (1000, 100)
    };

    assert!(tally[1] > same_least, "{tally:?}");
    assert!(tally[0] > different_least, "{tally:?}");
}

fn first(text: &str, file: u32) -> Stmt {
    let text: Arc<str> = text.into();

    parse_library_file(FileId(file), &text, TARGET, true)
        .unwrap()
        .stmts
        .remove(0)
}

#[test]
fn the_file_and_node_numbers_do_not_matter_but_the_place_does() {
    let src = "f :: (x: int) -> int { return x + 1; }";

    assert!(same(&first(src, 1), &first(src, 5)));
    assert!(!same(&first(src, 1), &first(&format!(" {src}"), 1)));
    assert!(!same(
        &first(src, 1),
        &first("f :: (x: int) -> int { return x + 2; }", 1)
    ));
    assert!(!same(
        &first(src, 1),
        &first("g :: (x: int) -> int { return x + 1; }", 1)
    ));
}

#[test]
fn a_body_or_value_that_does_not_parse_is_equal_to_the_same_failure_only() {
    let body = |inner: &str| first(&format!("f :: () {{ {inner} }}"), 1);
    let value = |inner: &str| first(&format!("N :: {inner};"), 1);

    assert!(same(&body("x := ;"), &body("x := ;")));
    assert!(!same(&body("x := ;"), &body("x := 1;")));
    assert!(!same(&body("x := ;"), &body("x := 1 +;")));
    assert!(same(&value("1 +"), &value("1 +")));
    assert!(!same(&value("1 +"), &value("1 + 2")));
}

#[test]
fn ranges_compare_where_a_body_is_without_reading_it() {
    let at = |src: &str| first(src, 1);
    let src = "f :: () { return 1; }";
    let lit = |stmt: &Stmt| {
        let crate::ast::StmtKind::Decl(decl) = &stmt.kind else {
            unreachable!()
        };
        let Some(crate::ast::ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) else {
            unreachable!()
        };

        lit.clone()
    };
    let (a, b) = (at(src), at(src));

    assert!(super::super::same_ranges(&a, &b));
    assert!(!super::super::same_ranges(
        &a,
        &at(" f :: () { return 1; }")
    ));
    // Same place and state, other text: a body is not read to tell.
    assert!(super::super::same_ranges(&a, &at("f :: () { return 2; }")));
    assert!(lit(&a).body_pending() && lit(&b).body_pending());
    assert!(!super::super::same_shape(&a, &at("f :: () { return 2; }")));
}
