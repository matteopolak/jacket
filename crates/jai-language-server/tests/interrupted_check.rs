//! A check that input interrupts leaves nothing behind, and requests are never interrupted.
//!
//! The interrupt state is process-wide, so every test here takes the shared `LOCK`, and nothing else
//! runs in this binary.
use std::sync::Arc;

use jai_language_server::{JsonSession, Limits, Range, TextChange};
use jaic::shared::Lock;
use test_support::lsp::{file_uri, lean_environment, lean_session, open_file, position, project};

use crate::LOCK;

const SOURCE: &str = "\
helper :: (a: int) -> int { return a + 1; }
other :: (b: int) -> int { return helper(b) * 2; }
main :: () {
    bad: int = \"text\";
    total := other(helper(2));
    tot
}
";

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn reset() {
    jaic::interrupt::request(false);
    jaic::interrupt::stop_after(0);
    let _ = jaic::interrupt::disarm();
}

fn shown(publications: &[(String, i32, Vec<jai_language_server::Diagnostic>)]) -> String {
    format!("{publications:?}")
}

#[test]
fn without_input_the_result_is_the_same() {
    let _guard = lock();

    reset();
    let uri = file_uri("/interrupt/same.jai");
    let mut stopped = lean_session();

    stopped.open(uri.clone(), 1, SOURCE.into()).unwrap();
    let mut plain = lean_session();

    plain.open(uri, 1, SOURCE.into()).unwrap();
    let expected = plain.publications();

    assert!(
        expected.iter().any(|(_, _, d)| !d.is_empty()),
        "the program has an error to publish"
    );
    let got = stopped
        .publications_unless_interrupted()
        .expect("nothing asked it to stop");

    assert_eq!(shown(&got), shown(&expected));
}

#[test]
fn a_check_stopped_in_the_middle_publishes_nothing_and_poisons_nothing() {
    let _guard = lock();

    reset();
    let uri = file_uri("/interrupt/middle.jai");
    let mut session = lean_session();

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    // Stop at the third body: some are checked already, others are not.
    jaic::interrupt::stop_after(3);
    assert!(session.publications_unless_interrupted().is_none());
    reset();
    assert_eq!(
        session.compile_counts().1,
        0,
        "the partial compile is not kept"
    );
    // The next check, undisturbed, is the one a fresh session gives.
    let again = session.publications();
    let mut fresh = lean_session();

    fresh.open(uri, 1, SOURCE.into()).unwrap();
    assert_eq!(shown(&again), shown(&fresh.publications()));
    assert!(again.iter().any(|(_, _, d)| !d.is_empty()));
}

#[test]
fn a_stopped_check_keeps_the_compile_requests_use() {
    let _guard = lock();

    reset();
    let uri = file_uri("/interrupt/kept.jai");
    let mut session = lean_session();

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    session.publications();
    let (compiles, alive) = session.compile_counts();
    // An edit declares a polymorphic struct, which is never added in place, so the program is
    // checked again; the check is stopped part way.
    let edit = jai_language_server::TextChange {
        range: None,
        range_length: None,
        text: SOURCE.replace("main :: () {", "Limit :: struct (n := 3) {}\nmain :: () {"),
    };

    session.change(&uri, 2, &[edit]).unwrap();
    jaic::interrupt::stop_after(2);
    assert!(session.publications_unless_interrupted().is_none());
    reset();
    assert_eq!(session.compile_counts().1, alive, "the older compile stays");
    assert!(session.compile_counts().0 > compiles);
}

#[test]
fn input_during_a_body_edit_leaves_the_body_whole() {
    let _guard = lock();

    reset();
    let uri = file_uri("/interrupt/body.jai");
    let mut session = lean_session();

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    session.publications();
    let compiles = session.compile_counts().0;
    let text = SOURCE.replace("return a + 1;", "return a + 2;");
    let edit = jai_language_server::TextChange {
        range: None,
        range_length: None,
        text: text.clone(),
    };

    session.change(&uri, 2, &[edit]).unwrap();
    // Input is waiting while the edited body is checked in the kept compile.
    jaic::interrupt::request(true);
    let _ = session.publications_unless_interrupted();

    reset();
    assert_eq!(
        session.compile_counts().0,
        compiles,
        "the body was replaced, not the program compiled again"
    );
    let mut fresh = lean_session();

    fresh.open(uri, 2, text).unwrap();
    assert_eq!(shown(&session.publications()), shown(&fresh.publications()));
}

#[test]
fn requests_are_never_interrupted() {
    let _guard = lock();

    reset();
    let uri = file_uri("/interrupt/requests.jai");
    let mut session = lean_session();

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    // Input is waiting and a stop is due, but these are not armed: they compile and answer.
    jaic::interrupt::request(true);
    jaic::interrupt::stop_after(1);
    let completion = session
        .completion(
            &uri,
            jai_language_server::Position {
                line: 5,
                character: 7,
            },
        )
        .unwrap();

    assert!(
        completion.items.iter().any(|i| i.label == "total"),
        "completion answered from a full compile"
    );
    let hover = session
        .hover(
            &uri,
            jai_language_server::Position {
                line: 4,
                character: 5,
            },
        )
        .unwrap();

    assert!(hover.is_some(), "hover answered");
    assert!(session.compile_counts().1 >= 1);
    reset();
}

#[test]
fn interrupted_warm_up_retries_without_caching_partial_modules() {
    let _guard = lock();

    reset();
    let dir = test_support::lsp::project(
        "interrupt-warm",
        &[
            ("main.jai", "main :: () { unique_warm }"),
            ("modules/Warm/module.jai", "unique_warm :: 42;"),
        ],
    );
    let uri = test_support::lsp::uri_of(&dir.join("main.jai"));
    let mut session = jai_language_server::Session::new(
        jai_language_server::Limits::default(),
        test_support::lsp::modules_environment(None),
    );

    session
        .open(uri.clone(), 1, "main :: () { unique_warm }".into())
        .unwrap();
    jaic::interrupt::stop_after(3);
    assert!(!session.warm_auto_import_unless_interrupted());
    reset();
    assert!(session.warm_auto_import_unless_interrupted());
    let result = session
        .completion(
            &uri,
            jai_language_server::Position {
                line: 0,
                character: 24,
            },
        )
        .unwrap();

    assert!(
        result
            .items
            .iter()
            .any(|item| item.label == "unique_warm" && !item.additional_edits.is_empty())
    );
}

#[test]
fn interrupted_lints_are_not_cached_and_retry_matches_fresh() {
    let _guard = lock();

    reset();
    let uri = file_uri("/interrupt/lints.jai");
    let text = "main :: () { unused := 42; }";
    let mut session = lean_session();

    session.open(uri.clone(), 1, text.into()).unwrap();
    // Populate only the semantic compile, leaving the lint pass cold.
    session
        .hover(
            &uri,
            jai_language_server::Position {
                line: 0,
                character: 14,
            },
        )
        .unwrap();
    let compiles = session.compile_counts().0;

    jaic::interrupt::stop_after(2);
    assert!(session.publications_unless_interrupted().is_none());
    assert_eq!(
        session.compile_counts().0,
        compiles,
        "the stop was in lint, not compile"
    );
    reset();
    let actual = session.publications();
    let mut fresh = lean_session();

    fresh.open(uri, 1, text.into()).unwrap();
    assert_eq!(shown(&actual), shown(&fresh.publications()));
    assert!(actual.iter().any(|(_, _, ds)| {
        ds.iter()
            .any(|d| d.code == jai_language_server::DiagnosticCode::rule("unused_variable"))
    }));
}

#[test]
fn interrupted_warm_up_keeps_completed_scans_but_retries_the_interrupted_file() {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    use jaic::sema::{FileSystem, NativeFs};

    struct StopOnB {
        stop: AtomicBool,
        reads: Lock<Vec<PathBuf>>,
    }

    impl FileSystem for StopOnB {
        fn read(&self, path: &Path) -> Option<Vec<u8>> {
            self.reads.borrow_mut().push(path.to_path_buf());

            if path.ends_with("B/module.jai") && self.stop.swap(false, Relaxed) {
                jaic::interrupt::request(true);
            }

            NativeFs.read(path)
        }

        fn is_file(&self, path: &Path) -> bool {
            NativeFs.is_file(path)
        }

        fn is_dir(&self, path: &Path) -> bool {
            NativeFs.is_dir(path)
        }

        fn canonical(&self, path: &Path) -> PathBuf {
            NativeFs.canonical(path)
        }

        fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
            NativeFs.list_dir(path)
        }

        fn stamp(&self, path: &Path) -> Option<u64> {
            NativeFs.stamp(path)
        }
    }

    let _guard = lock();

    reset();
    let dir = test_support::lsp::project(
        "warm-progress",
        &[
            ("main.jai", "main :: () {}"),
            ("stdlib/A/module.jai", "alpha_symbol :: 1;"),
            ("stdlib/B/module.jai", "bravo_symbol :: 2;"),
        ],
    );
    let fs = Arc::new(StopOnB {
        stop: AtomicBool::new(true),
        reads: Lock::default(),
    });
    let mut environment = test_support::lsp::environment_at(dir.join("stdlib"), None);

    environment.fs = fs.clone();
    let mut session =
        jai_language_server::Session::new(jai_language_server::Limits::default(), environment);

    session
        .open(
            test_support::lsp::uri_of(&dir.join("main.jai")),
            1,
            "main :: () {}".into(),
        )
        .unwrap();
    assert!(!session.warm_auto_import_unless_interrupted());
    assert!(
        fs.reads
            .borrow()
            .iter()
            .any(|p| p.ends_with("A/module.jai"))
    );
    reset();
    fs.reads.borrow_mut().clear();
    assert!(session.warm_auto_import_unless_interrupted());
    let reads = fs.reads.borrow();

    assert!(
        !reads.iter().any(|p| p.ends_with("A/module.jai")),
        "completed work was discarded: {reads:?}"
    );
    assert!(
        reads.iter().any(|p| p.ends_with("B/module.jai")),
        "the interrupted file must be retried"
    );
}

#[test]
fn a_publication_stopped_again_and_again_finishes() {
    let _guard = lock();

    reset();
    let mut json = JsonSession::new(Limits::default(), lean_environment());
    let uri = file_uri("/interrupt/starved.jai");
    let initialize = serde_json::json!(
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}
    );
    let open = serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params":
        {"textDocument": {"uri": uri.as_str(), "languageId": "jai", "version": 1, "text": SOURCE}}});

    json.defer_publications(true);
    json.handle_json(&initialize.to_string()).unwrap();
    json.handle_json(&open.to_string()).unwrap();

    // A client that asks more often than the check takes: every try finds a request waiting.
    let published = (0..4).any(|_| {
        jaic::interrupt::request(true);
        let out = json.flush_publications_unless_interrupted().unwrap();

        out.iter()
            .any(|m| m.contains("textDocument/publishDiagnostics"))
    });

    reset();
    assert!(published, "the check never finished");
}

/// `main` calls through a variable, so an edit of its body updates the lifetime lints' table of
/// call targets, which a debug build compares with a build of the whole table.
const CALLS_THROUGH: &str = "\
release :: (x: *int) {}
keep :: (x: *int) {}
main :: () {
    f := release;
    value: int;
    f(*value);
}
";

/// Input can arrive at any point of the lints that follow an edit, also as a debug build is
/// making what it compares the update with. The stopped pass is thrown away, whatever it holds.
#[test]
fn input_at_any_point_of_an_edits_lints_stops_them() {
    let _guard = lock();
    let dir = project("stopped-targets", &[("main.jai", CALLS_THROUGH)]);
    let at = CALLS_THROUGH.find("= release").unwrap();
    let edit = TextChange {
        range: Some(Range {
            start: position(CALLS_THROUGH, at),
            end: position(CALLS_THROUGH, at + "= release".len()),
        }),
        range_length: None,
        text: "= keep".into(),
    };

    // The update's comparison build is among the first points the pass asks whether to stop.
    for polls in 1..=16 {
        reset();
        let (mut session, uri, _) = open_file(&dir, "main.jai");

        session.publications();
        session
            .change(&uri, 2, std::slice::from_ref(&edit))
            .unwrap();
        jaic::interrupt::stop_after(polls);
        let _ = session.publications_unless_interrupted();
    }

    reset();
}
