//! The value an inlay hint shows after a `#run` follows the code: an edit of the block that
//! returns another value shows the new value in a kept compile, without an error in between.
// Ours: regression tests for the stale `#run` hint.
use jaic::target::TargetOs;
use serde_json::json;
use test_support::lsp::project;
use test_support::lsp::server::{Doc, Expect::*, Server, Setup};

fn run_hints(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .inlay_hints(doc)
        .into_iter()
        .map(|(_, label)| label)
        .filter(|label| label.starts_with('='))
        .collect()
}

/// `program` on disk as `main.jai` of a folder named after `name`, open in a server that `setup`
/// starts. The folder lives as long as the first value.
fn opened(setup: Setup, name: &str, program: &str) -> (test_support::TempDir, Server, Doc) {
    let dir = project(name, &[("main.jai", program)]);
    let mut server = setup.start();
    let doc = server.open(dir.join("main.jai").to_str().unwrap(), program);

    (dir, server, doc)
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
    let (_dir, mut server, mut main) = opened(Setup::stdlib(), "run-hint-early-return", BEFORE);

    assert_eq!(run_hints(&mut server, &main), ["= \"0.3.9-dev\""]);

    let edited = BEFORE.replace(
        "    revision :=",
        "    return \"0.3.9-hello\";\n    revision :=",
    );

    server.replace(&mut main, &edited);
    assert_eq!(run_hints(&mut server, &main), ["= \"0.3.9-hello\""]);
}

#[test]
fn an_edit_of_a_procedure_a_run_calls_updates_the_hint() {
    let before =
        "answer :: () -> int {\n    return 41;\n}\nSIZE :: #run answer();\nmain :: () {}\n";
    let (_dir, mut server, mut main) = opened(Setup::stdlib(), "run-hint-callee", before);

    assert_eq!(run_hints(&mut server, &main), ["= 41"]);
    server.replace(&mut main, &before.replace("41", "42"));
    assert_eq!(run_hints(&mut server, &main), ["= 42"]);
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
    let (_dir, mut server, main) = opened(Setup::stdlib(), "run-hint-clock", CLOCK);
    let hints = run_hints(&mut server, &main);
    let year: i64 = hints[0].trim_start_matches("= ").parse().unwrap();

    assert!(
        year >= 2026,
        "the sandbox's fixed clock says 2023: {hints:?}"
    );
    server
        .hover(&main, "#run")
        .check(&[Has("Read the clock when last evaluated")]);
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
    let setup = Setup::stdlib().settings(json!({ "compileTime": { "runInEditor": false } }));
    let (_dir, mut server, main) = opened(setup, "run-hint-process", PROCESS);

    assert_eq!(
        run_hints(&mut server, &main),
        ["= (needs the build: starts a process)"]
    );
}

const WINDOWS_PROCESS: &str = "\
#import \"Process\";
ANSWER :: #run -> string {
    result, output := run_command(\"cmd\", \"/c\", \"echo hi\", capture_and_return_output = true);
    if result.type == .EXITED return output;
    return \"failed\";
}
main :: () {}
";

/// Windows' library asks for the text of the refusal's error code before it returns.
#[test]
fn a_windows_run_that_starts_a_process_needs_the_build() {
    let setup = Setup::modules(TargetOs::Windows)
        .settings(json!({ "compileTime": { "runInEditor": false } }));
    let (_dir, mut server, main) = opened(setup, "run-hint-windows-process", WINDOWS_PROCESS);

    assert_eq!(
        run_hints(&mut server, &main),
        ["= (needs the build: starts a process)"]
    );
}
