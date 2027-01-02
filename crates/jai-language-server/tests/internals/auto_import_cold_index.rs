//! The stdlib scans do not stay in the auto-import index.

use jai_language_server::{Limits, Session};
use test_support::lsp::{end_of, modules_environment, project, uri_of};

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
