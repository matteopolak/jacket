//! The value an inlay hint shows after a `#run` follows the code: an edit of the block that
//! returns another value shows the new value in a kept compile, without an error in between.
// Ours: regression tests for the stale `#run` hint.
use jai_language_server::{DocumentUri, Position, Range, Session, TextChange};
use test_support::lsp::{project, session, uri_of};

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

fn run_hints(s: &Session, uri: &DocumentUri, lines: u32) -> Vec<String> {
    let whole = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: lines,
            character: 0,
        },
    };

    s.inlay_hints(uri, whole)
        .unwrap()
        .into_iter()
        .filter(|h| h.label.starts_with('='))
        .map(|h| h.label)
        .collect()
}

const BEFORE: &str = "\
#import \"Basic\";
VERSION :: #run -> string {
    revision := \"dev\";
    return sprint(\"0.3.9-%\", revision);
}
main :: () {}
";

#[test]
fn an_edit_adding_an_early_return_updates_the_hint() {
    let dir = project("run-hint-early-return", &[("main.jai", BEFORE)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, BEFORE.into()).unwrap();
    assert_eq!(run_hints(&s, &uri, 8), ["= \"0.3.9-dev\""]);

    let edited = BEFORE.replace(
        "    revision :=",
        "    return \"0.3.9-hello\";\n    revision :=",
    );

    replace(&mut s, &uri, 2, &edited);
    assert_eq!(run_hints(&s, &uri, 9), ["= \"0.3.9-hello\""]);
}

#[test]
fn an_edit_of_a_procedure_a_run_calls_updates_the_hint() {
    let before =
        "answer :: () -> int {\n    return 41;\n}\nSIZE :: #run answer();\nmain :: () {}\n";
    let dir = project("run-hint-callee", &[("main.jai", before)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, before.into()).unwrap();
    assert_eq!(run_hints(&s, &uri, 6), ["= 41"]);
    replace(&mut s, &uri, 2, &before.replace("41", "42"));
    assert_eq!(run_hints(&s, &uri, 6), ["= 42"]);
}

const CLOCK: &str = "\
#import \"Basic\";
YEAR :: #run -> int {
    return to_calendar(current_time_consensus()).year;
}
main :: () {}
";

#[test]
fn a_run_that_reads_the_clock_shows_the_current_year() {
    let dir = project("run-hint-clock", &[("main.jai", CLOCK)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, CLOCK.into()).unwrap();
    let hints = run_hints(&s, &uri, 6);
    let year: i64 = hints[0].trim_start_matches("= ").parse().unwrap();

    assert!(
        year >= 2026,
        "the sandbox's fixed clock says 2023: {hints:?}"
    );
    let hover = s
        .hover(&uri, test_support::lsp::at(CLOCK, "#run"))
        .unwrap()
        .expect("a hover on the #run");

    assert!(
        format!("{hover:?}").contains("Read the clock when last evaluated"),
        "{hover:?}"
    );
}

const PROCESS: &str = "\
#import \"Basic\";
#import \"Process\";
VERSION :: #run -> string {
    result, output, errors, timed_out := run_command(\"git\", \"rev-parse\", \"--short\", \"HEAD\", capture_and_return_output = true);
    if result.type == .EXITED return output;
    return \"0.3.9-dev\";
}
main :: () {}
";

#[test]
fn a_run_that_starts_a_process_in_the_sandbox_needs_the_build() {
    let dir = project("run-hint-process", &[("main.jai", PROCESS)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.set_run_in_editor(false);
    s.open(uri.clone(), 1, PROCESS.into()).unwrap();
    assert_eq!(
        run_hints(&s, &uri, 9),
        ["= (needs the build: starts a process)"]
    );
}
