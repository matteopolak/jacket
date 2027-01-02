//! A call whose argument does not fit is an error at the call, in the file that has it. The file
//! that declares the procedure shows no error for it: the declaration is not wrong.
use test_support::lsp::project;
use test_support::lsp::server::{Doc, Server, Setup};

const LIB: &str = "needs :: (name: string) -> bool {\n    return name.count > 0;\n}\n";
const MAIN: &str = "#load \"lib.jai\";\nmain :: () {\n    needs(3);\n}\n";

/// The line and severity of each type-checker diagnostic of `doc`.
fn checks(server: &mut Server, doc: &Doc) -> Vec<(u32, u8)> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| (d.range.start.line, d.severity))
        .collect()
}

#[test]
fn a_call_mismatch_is_anchored_at_the_call_and_not_at_the_declaration() {
    let dir = project(
        "call-mismatch-anchor",
        &[("lib.jai", LIB), ("main.jai", MAIN)],
    );
    // No workspace folder: the files are opened by their paths.
    let mut server = Setup::stdlib().start();
    let lib = server.open_disk(dir.path().join("lib.jai").to_str().unwrap());
    let main = server.open_disk(dir.path().join("main.jai").to_str().unwrap());

    assert_eq!(checks(&mut server, &main), [(2, 1)], "{MAIN}");
    assert_eq!(checks(&mut server, &lib), [], "{LIB}");
}
