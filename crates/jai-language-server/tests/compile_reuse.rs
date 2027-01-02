//! A compile is reused while only buffers it never read change.

use test_support::lsp::project;
use test_support::lsp::server::{Doc, Server, Setup};


/// The errors published for `doc` (lints left out).
fn errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_new_buffer_the_program_looks_for_recompiles_it() {
    let main = "#load \"gen.jai\";\nmain :: () { generated(); }\n";
    let dir = project("reuse-new-buffer", &[("main.jai", main)]);
    let mut server = Setup::stdlib().start();
    let main = server.open(dir.join("main.jai").to_str().unwrap(), main);

    assert!(
        !errors(&mut server, &main).is_empty(),
        "gen.jai does not exist yet"
    );
    // A buffer for the file the `#load` asked for, never saved: the program can load it now.
    server.open(
        dir.join("gen.jai").to_str().unwrap(),
        "generated :: () {}\n",
    );
    assert_eq!(errors(&mut server, &main), Vec::<String>::new());
}

#[test]
fn a_buffer_compile_time_code_read_recompiles_the_program() {
    let main = "#import \"Basic\";\n#import \"File\";\nDATA :: #run read_entire_file(\"#DIR/data.txt\");\nmain :: () {\n    #assert DATA == \"one\";\n}\n";
    let dir = project("reuse-run-read", &[("data.txt", "one")]);
    let main = main.replace("#DIR", &jacket_config::slashed(&dir));

    std::fs::write(dir.join("main.jai"), &main).unwrap();
    let mut server = Setup::stdlib().start();
    let main = server.open(dir.join("main.jai").to_str().unwrap(), &main);
    let mut data = server.open(dir.join("data.txt").to_str().unwrap(), "one");

    assert_eq!(errors(&mut server, &main), Vec::<String>::new());
    server.replace(&mut data, "two");
    let after = errors(&mut server, &main);

    assert!(
        after
            .iter()
            .any(|m| m.contains("#assert") || m.contains("assert")),
        "the edited data.txt must reach the `#run`: {after:?}"
    );
}
