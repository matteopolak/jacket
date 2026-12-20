//! The suppression comments of a file are read once, however many files with warnings are asked about.
//!
//! Ours: when the language server lexes and parses a file for its warnings.
//!
//! The count is process-wide, so this is a binary of its own: beside the other tests it would also count
//! their files whenever they run as threads of one process.
use std::sync::Arc;

use test_support::lsp::{session_over, uri_of};
use test_support::tmp::TempDir;

/// Files that each hold a warning the compiler makes.
const FILES: usize = 24;

#[test]
fn diagnostics_read_the_suppressions_of_each_file_once() {
    let project = TempDir::new("jailsp-index-warning-files");
    let mut main = String::new();
    let mut calls = String::new();

    for i in 0..FILES {
        project.write_all(&[(
            &format!("part{i}.jai"),
            &format!("part_{i} :: (a: s32) -> s64 {{ return cast(s64) a << 3; }}\n"),
        )]);
        main += &format!("#load \"part{i}.jai\";\n");
        calls += &format!("part_{i}(1); ");
    }

    main += &format!("main :: () {{ {calls} }}\n");
    project.write_all(&[
        ("main.jai", &main.clone()),
        ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
    ]);
    let mut s = session_over(Arc::new(jaic::sema::NativeFs), &[], None);

    s.set_workspace_folders(vec![project.path().to_path_buf()]);

    s.open(uri_of(&project.path().join("main.jai")), 1, main)
        .unwrap();

    for i in 0..FILES {
        let part = project.path().join(format!("part{i}.jai"));
        let text = std::fs::read_to_string(&part).unwrap();
        let uri = uri_of(&part);

        s.open(uri.clone(), 1, text).unwrap();

        let found = s.diagnostics(&uri).unwrap();

        assert!(
            found.iter().any(|d| d.message.contains("shifts in")),
            "{found:?}"
        );
    }

    let tables = jaic::stats::SUPPRESSION_TABLES.get();

    assert!(
        tables <= 2 * FILES as u64,
        "{tables} files read for {FILES} files with warnings"
    );
}
