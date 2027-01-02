//! What the editor holds, and what is on disk, is what a program is checked against after
//! files are closed, opened again or changed on disk.
use std::path::Path;

use serde_json::json;
use test_support::lsp::project;
use test_support::lsp::server::{Doc, FileChange, Server, Setup};

/// A server for a client that asks for diagnostics, with nothing open.
fn start() -> Server {
    Setup::stdlib()
        .capabilities(json!({ "textDocument": { "diagnostic": {} } }))
        .start()
}

/// Opens the file at `path` with `text`.
fn open(server: &mut Server, path: &Path, text: &str) -> Doc {
    server.open(path.to_str().unwrap(), text)
}

/// How many errors there are in `doc`.
#[track_caller]
fn errors(server: &mut Server, doc: &Doc) -> usize {
    server
        .pull_diagnostics(doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .count()
}

const MAIN: &str =
    "#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { x := from_a(); y := from_b(); }\n";

const A: &str = "from_a :: () -> int { return 1; }\n";
const B: &str = "from_b :: () -> int { return 2; }\n";
const RENAMED: &str = "from_c :: () -> int { return 2; }\n";

#[test]
fn a_file_closed_unsaved_and_opened_again_still_reaches_its_program() {
    let dir = project(
        "reopen-unsaved",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let b = dir.join("b.jai");
    let mut server = start();
    let main = open(&mut server, &dir.join("main.jai"), MAIN);

    assert_eq!(errors(&mut server, &main), 0);
    let mut doc = open(&mut server, &b, B);

    server.replace(&mut doc, RENAMED);
    assert_eq!(errors(&mut server, &main), 1);
    server.close(doc);
    assert_eq!(errors(&mut server, &main), 0);
    let mut doc = open(&mut server, &b, B);

    assert_eq!(errors(&mut server, &main), 0);
    server.replace(&mut doc, RENAMED);
    assert_eq!(errors(&mut server, &main), 1);
}

#[test]
fn a_closed_file_put_back_to_its_last_good_text_loses_the_error() {
    let dir = project(
        "revert-on-disk",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let b = dir.join("b.jai");
    let mut server = start();
    let main = open(&mut server, &dir.join("main.jai"), MAIN);

    assert_eq!(errors(&mut server, &main), 0);

    for _ in 0..2 {
        std::fs::write(&b, RENAMED).unwrap();
        server.file_changed(b.to_str().unwrap(), FileChange::Changed);
        assert_eq!(errors(&mut server, &main), 1);
        std::fs::write(&b, B).unwrap();
        server.file_changed(b.to_str().unwrap(), FileChange::Changed);
        assert_eq!(errors(&mut server, &main), 0);
    }
}
