//! A request never builds the auto-import module index: a session that defers compiles (the
//! transport's mode) offers no auto imports, and asks again, until the idle warm-up has read it.
use jai_language_server::{Limits, Session};
use jaic::target::TargetOs;
use test_support::lsp::server::{Completion, Setup};
use test_support::lsp::{end_of, modules_environment, project, uri_of};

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

/// The stdlib's modules are shared between sessions, so a session's own scans of its files are
/// not kept once the module list is made.
#[test]
fn the_stdlib_scans_do_not_stay_in_the_index() {
    let dir = project(
        "stdlib-scans",
        &[("main.jai", "#import \"Basic\";\nmain :: () { meas }")],
    );
    let path = dir.join("main.jai");
    let text = "#import \"Basic\";\nmain :: () { meas }";
    let mut s = Session::new(Limits::default(), modules_environment(None));

    s.open(uri_of(&path), 1, text.into()).unwrap();
    s.warm_auto_import();
    let _ = s.completion(&uri_of(&path), end_of(text, "meas")).unwrap();

    assert_eq!(s.retained_scans_under(&test_support::lsp::stdlib()), 0);
}
