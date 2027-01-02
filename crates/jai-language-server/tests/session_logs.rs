//! A session's log lines are about its own compiles.

use test_support::lsp::server::Setup;

#[test]
fn what_a_compile_did_with_the_unit_cache_is_logged_by_its_session() {
    let program = "#import \"Basic\";\nmain :: () {}\n";
    let (mut compiled, main) = Setup::stdlib().open(program);

    compiled.diagnostics(&main);
    // Log lines go out with the answer to the next message.
    compiled.document_symbols(&main);

    let other = Setup::stdlib().start().take_logs();

    assert!(other.is_empty(), "{other:?}");
    let logs = compiled.take_logs();

    assert!(
        logs.iter().any(|line| line.starts_with("jailsp: ")),
        "{program}{logs:?}"
    );
}
