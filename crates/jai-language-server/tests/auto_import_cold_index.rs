//! A request never builds the auto-import module index: a session that defers compiles (the
//! transport's mode) offers no auto imports, and asks again, until the idle warm-up has read it.
use jaic::target::TargetOs;
use test_support::lsp::project;
use test_support::lsp::server::{Completion, Setup};

fn auto_imports(list: &Completion) -> usize {
    list.items
        .iter()
        .filter(|i| !i.additional_edits.is_empty())
        .count()
}

#[test]
fn auto_imports_wait_for_the_warm_up() {
    let dir = project(
        "cold-index",
        &[
            ("main.jai", "main :: () { meas }"),
            (
                "modules/Facade/module.jai",
                "measure :: (n: int) -> int { return n; }",
            ),
        ],
    );
    // The folder is not a workspace folder: the module is found beside the main file.
    let mut server = Setup::modules(TargetOs::Linux).defer_compiles().start();
    let main = server.open(
        dir.join("main.jai").to_str().unwrap(),
        "main :: () { meas }",
    );
    let cold = server.completion(&main, "meas| }");

    assert_eq!(auto_imports(&cold), 0, "{cold:?}");
    assert!(cold.is_incomplete, "the client asks again");
    server.warm_up();
    let warm = server.completion(&main, "meas| }");

    assert!(auto_imports(&warm) > 0, "{warm:?}");
}
