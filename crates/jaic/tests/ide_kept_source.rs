//! A linter's compile keeps the tokens and tree of the files it records, so they are not read
//! again when the compile is done.
//!
//! Ours: what a lint compile holds on to for the linter.
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::FileId;
use test_support::TempDir;

/// Whether a compile with `keep_lexed` kept each of the files `main.jai`, `lib/other.jai` and
/// `bad.jai`, when only `lib` and `bad.jai` are recorded.
fn kept(keep_lexed: bool) -> [bool; 3] {
    let dir = TempDir::new("jaic-kept-source");
    // The spelling the compiler reports: on Windows without `std`'s verbatim prefix.
    let root = jaic_syntax::canonicalize(dir.path()).unwrap();

    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(
        root.join("main.jai"),
        "#load \"lib/other.jai\";\n#load \"bad.jai\";\nmain :: () { other(); }\n",
    )
    .unwrap();
    std::fs::write(root.join("lib/other.jai"), "other :: () {} // note\n").unwrap();
    std::fs::write(root.join("bad.jai"), "bad :: ( {\n").unwrap();

    let mut options = Options::host();

    options.preload = None;
    options.runtime_support = false;

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    let mut facts = IdeFacts::new(vec![
        IdeRoot::Under(root.join("lib")),
        IdeRoot::Under(root.join("bad.jai")),
    ]);

    facts.lint = true;
    facts.keep_lexed = keep_lexed;
    compiler.ed.record(facts);
    compiler
        .compile_sources(&[ProgramSource::File(root.join("main.jai"))])
        .ok();

    ["main.jai", "lib/other.jai", "bad.jai"].map(|name| {
        (0..16).map(FileId).any(|file| {
            compiler
                .src
                .sources
                .try_get(file)
                .is_some_and(|source| source.path.to_path().ends_with(name))
                && compiler
                    .ide_lexed_source(file)
                    .is_some_and(|(_, lexed)| !lexed.comments.is_empty())
        })
    })
}

#[test]
fn only_recorded_files_that_parse_are_kept() {
    assert_eq!(kept(true), [false, true, false]);
    assert_eq!(kept(false), [false, false, false]);
}
