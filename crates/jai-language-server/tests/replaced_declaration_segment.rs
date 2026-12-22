//! A declaration replaced in a compile that loads files before it parses the new text.

use jai_language_server::{Limits, Position, Session, TextChange};
use test_support::lsp::{repo_path, stdlib, uri_of};

use crate::typing_files;

#[test]
fn a_replacement_that_loads_files_first_is_mapped_to_the_source_it_made() {
    let dir = repo_path("tests/lsp/incremental");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let names = ["main.jai", "loaded.jai", "Geometry.jai"];
    let mut s = Session::new(
        Limits::default(),
        typing_files::native_environment(stdlib()),
    );

    s.set_auto_import(false);

    for name in names {
        s.open(uri_of(&dir.join(name)), 1, read(name)).unwrap();
    }

    for name in names {
        s.diagnostics(&uri_of(&dir.join(name))).unwrap();
    }

    let uri = uri_of(&dir.join("main.jai"));
    let replace = |text: &str| TextChange {
        range: None,
        range_length: None,
        text: text.to_owned(),
    };

    // The check of a broken import stops early, so the next replacement still has files to load.
    let broken = read("main.jai").replacen("#import \"Basic\";", "#import \"\"Basic;", 1);

    s.change(&uri, 2, &[replace(&broken)]).unwrap();
    let at = Position {
        line: 2,
        character: 9,
    };

    s.hover(&uri, at).unwrap();
    s.semantic_tokens(&uri).unwrap();

    // A debug build checks that every span of the replacement has a place in the text.
    let edited = broken.replacen("b: int) -> int {", "b: int) - int {", 1);

    s.change(&uri, 3, &[replace(&edited)]).unwrap();
    assert!(!s.diagnostics(&uri).unwrap().is_empty());
}
