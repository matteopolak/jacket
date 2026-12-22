//! A file-level `#if` read from its text before its tokens are made (`lexer::raw_if`).
//! Ours: the syntax trees of the POSIX and Windows files of the standard library, for the targets
//! it builds for, are the same with the condition read from the text and from its tokens.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::{PlatformTarget, parse_library_file};
use crate::source::FileId;

const fn target(os: &'static str, cpu: &'static str, architecture: &'static str) -> PlatformTarget {
    PlatformTarget {
        os,
        cpu,
        architecture,
    }
}

const TARGETS: [PlatformTarget; 4] = [
    target("LINUX", "X64", "X64"),
    target("LINUX", "CUSTOM", "ARM"),
    target("MACOS", "ARM64", "ARM64"),
    target("WINDOWS", "X64", "X64"),
];

/// Files over this many bytes are left to the condition test, to keep a debug build quick.
const MAX_FILE: usize = 40_000;

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read.flatten().collect();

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

#[test]
fn a_condition_read_from_the_text_gives_the_tree_its_tokens_give() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut files = Vec::new();

    for dir in [
        "internal/bindings/posix",
        "internal/bindings/windows-api",
        "POSIX",
        "Windows",
        "prelude",
    ] {
        jai_files(&root.join(dir), &mut files);
    }

    assert!(files.len() > 50, "{} files", files.len());

    // Miri reads the first small file that has a condition.
    if cfg!(miri) {
        files.retain(|path| {
            std::fs::metadata(path).is_ok_and(|meta| meta.len() < 2000)
                && std::fs::read_to_string(path).unwrap().contains("#if ")
        });
        files.truncate(1);
    }

    let (mut conditions, mut checked) = (0, 0);

    for path in &files {
        let text: Arc<str> = std::fs::read_to_string(path).unwrap().into();

        if text.len() > MAX_FILE {
            continue;
        }

        conditions += text.matches("#if ").count();

        for target in TARGETS {
            crate::lexer::set_raw_if_off(true);
            let from_tokens = parse_library_file(FileId(1), &text, target, false);

            crate::lexer::set_raw_if_off(false);
            let from_text = parse_library_file(FileId(1), &text, target, false);

            checked += 1;

            match (from_tokens, from_text) {
                (Ok(a), Ok(b)) => {
                    let (a, b) = (debug_text(&a.stmts), debug_text(&b.stmts));

                    if a != b {
                        let at = a
                            .bytes()
                            .zip(b.bytes())
                            .position(|(x, y)| x != y)
                            .unwrap_or(a.len().min(b.len()));
                        let around = |t: &str| {
                            t[at.saturating_sub(200)..(at + 200).min(t.len())].to_string()
                        };

                        panic!(
                            "{} for {target:?}:\n tokens: {}\n   text: {}",
                            path.display(),
                            around(&a),
                            around(&b)
                        );
                    }
                }
                (Err(_), Err(_)) => {}
                (a, b) => panic!(
                    "{} for {target:?}: {} against {}",
                    path.display(),
                    a.is_ok(),
                    b.is_ok()
                ),
            }
        }
    }

    println!("{checked} parses, {conditions} conditions");
    assert!(cfg!(miri) || conditions > 100, "{conditions} conditions");
}
