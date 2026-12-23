//! A session's log lines are about its own compiles.

use test_support::lsp::{session, uri};

#[test]
fn what_a_compile_did_with_the_unit_cache_is_logged_by_its_session() {
    let mut compiled = session();

    compiled
        .open(uri(), 1, "#import \"Basic\";\nmain :: () {}\n".into())
        .unwrap();
    compiled.diagnostics(&uri()).unwrap();

    assert!(session().take_logs().is_empty());
    assert!(
        compiled
            .take_logs()
            .iter()
            .any(|line| line.starts_with("jailsp: ")),
    );
}
