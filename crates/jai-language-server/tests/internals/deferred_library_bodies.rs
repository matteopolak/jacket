//! Which stdlib bodies the editor check leaves unchecked.

use jai_language_server::{DocumentUri, Session, Stage};
use test_support::lsp::{session, uri};

use crate::deferred_library_bodies::{LINTS, PROGRAMS};

fn open(defer: bool, text: &str) -> Session {
    let mut s = session();

    s.defer_library_bodies(defer);
    s.open(
        DocumentUri::parse("file:///lsp-test/jacket.toml").unwrap(),
        1,
        LINTS.into(),
    )
    .unwrap();
    s.open(uri(), 1, text.into()).unwrap();
    s
}

#[test]
fn compile_time_code_still_runs_stdlib_procedures() {
    let text = PROGRAMS[3];
    let s = open(true, text);

    s.staged_unless_interrupted(Stage::Compile).unwrap();
    // The run asked for the bodies it calls, before any lint did.
    assert!(s.deferred_library_bodies().1 > 0);
    let diagnostics = s.diagnostics(&uri()).unwrap();

    assert!(
        diagnostics
            .iter()
            .all(|d| d.severity != jai_language_server::DiagnosticSeverity::Error),
        "{diagnostics:?}"
    );
}

#[test]
fn the_compile_leaves_stdlib_bodies_unchecked_until_something_asks() {
    let on = open(true, PROGRAMS[0]);
    let off = open(false, PROGRAMS[0]);

    on.staged_unless_interrupted(Stage::Compile).unwrap();
    off.staged_unless_interrupted(Stage::Compile).unwrap();
    let (deferred, promoted) = on.deferred_library_bodies();

    assert!(deferred > 0, "{deferred} bodies deferred");
    assert_eq!(promoted, 0, "nothing needed one yet");
    assert_eq!(off.deferred_library_bodies(), (0, 0));
    // The lints read what the code calls: they ask for every body.
    on.staged_unless_interrupted(Stage::Full).unwrap();
    let (left, promoted) = on.deferred_library_bodies();

    assert_eq!(left, 0);
    assert!(promoted >= deferred, "{promoted} of {deferred}");
}

#[test]
fn a_library_file_open_in_the_editor_is_checked_whole() {
    let mut s = session();

    s.defer_library_bodies(true);
    let path = test_support::lsp::stdlib().join("Basic/module.jai");
    let text = std::fs::read_to_string(&path).unwrap();
    let library = test_support::lsp::uri_of(&path);

    s.open(library.clone(), 1, text).unwrap();
    s.staged_unless_interrupted(Stage::Compile).unwrap();
    assert_eq!(s.deferred_library_bodies().0, 0);
}
