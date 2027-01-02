//! An `#import` whose arguments are refused loads nothing, and checking the bodies after an
//! edit has to end all the same.
use test_support::lsp::server::{Change, Setup};

const PROGRAM: &str = "Mod :: #import,string \"#module_parameters(FLAG := false);\\nvalue :: 1;\"(MISSING = true);\n\nmain :: () {}\n";

#[test]
fn an_edit_beside_a_refused_import_argument_is_answered() {
    let (mut server, mut main) = Setup::stdlib().open(PROGRAM);

    // A new line in front of the import.
    server.change(
        &mut main,
        &[Change {
            marked: "|Mod ::",
            new: "\n",
        }],
    );

    let found = server.diagnostics(&main);

    assert!(
        found.iter().any(|d| d.message.contains("`MISSING`")),
        "{}\n{found:#?}",
        main.text()
    );
}
