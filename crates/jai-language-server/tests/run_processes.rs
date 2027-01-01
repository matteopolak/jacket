//! A `#run` in a trusted workspace starts real programs, and shows what they answered. An
//! untrusted workspace, or one that turned `compileTime.runInEditor` off, does not.
// Ours: regression tests for `#run` hints that start processes in the editor.

use serde_json::{Value, json};
use test_support::lsp::server::{Change, Doc, Server, Setup};
use test_support::tmp::TempDir;

fn run_hints(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .inlay_hints(doc)
        .into_iter()
        .map(|(_, label)| label)
        .filter(|label| label.starts_with('='))
        .collect()
}

/// A workspace whose `main.jai` holds `text`, on disk and open.
fn trusted(setup: Setup, text: &str) -> (Server, Doc) {
    let mut server = setup.project(&[("main.jai", text)]).start();
    let main = server.open_disk("main.jai");

    (server, main)
}

fn run_in_editor(on: bool) -> Value {
    json!({ "compileTime": { "runInEditor": on } })
}

/// A constant that runs `command` through the platform's shell and returns what it printed, trimmed.
fn constant(command: &str) -> String {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/c")
    } else {
        ("/bin/sh", "-c")
    };

    format!(
        "#import \"Basic\";\n#import \"Process\";\n#import \"String\";\n\
         ANSWER :: #run -> string {{\n    \
         result, output := run_command(\"{shell}\", \"{flag}\", \"{command}\", capture_and_return_output = true);\n    \
         if result.type == .EXITED return trim(output);\n    \
         return \"failed\";\n}}\nmain :: () {{}}\n"
    )
}

/// A command that appends a line to `marker` and then prints `hi`.
fn marking(marker: &std::path::Path) -> String {
    let path = marker.display().to_string().replace('\\', "/");

    if cfg!(windows) {
        format!("echo x>> {path} & echo hi")
    } else {
        format!("echo x >> '{path}'; echo hi")
    }
}

/// A command that does nothing for a minute.
fn hanging() -> &'static str {
    if cfg!(windows) {
        "ping -n 60 127.0.0.1 > nul"
    } else {
        "sleep 60; echo done"
    }
}

/// A command that writes without end.
fn flooding() -> &'static str {
    if cfg!(windows) {
        "for /l %i in (1,1,100000000) do @echo yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy"
    } else {
        "yes; echo done"
    }
}

#[test]
fn a_trusted_workspace_runs_the_program() {
    let text = constant("echo hi");
    let (mut s, main) = trusted(Setup::stdlib(), &text);

    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{text}");

    let hover = s.hover(&main, "#run").text;

    assert!(
        hover.contains("Ran `") && hover.contains("echo hi") && hover.contains(" at "),
        "{text}: {hover}"
    );
}

#[test]
fn an_untrusted_workspace_starts_nothing() {
    let dir = TempDir::new("run-process-untrusted");
    let marker = dir.join("starts");
    let text = constant(&marking(&marker));
    let (mut s, main) = trusted(Setup::stdlib().settings(json!({ "trusted": false })), &text);
    let hints = run_hints(&mut s, &main);

    assert_eq!(hints, Vec::<String>::new(), "{text}");
    assert!(!marker.exists(), "{text}");
}

#[test]
fn with_the_setting_off_a_run_needs_the_build() {
    let text = constant("echo hi");
    let (mut s, main) = trusted(Setup::stdlib().settings(run_in_editor(false)), &text);

    assert_eq!(
        run_hints(&mut s, &main),
        ["= (needs the build: starts a process)"],
        "{text}"
    );
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let text = constant(hanging());
    let started = std::time::Instant::now();
    let (mut s, main) = trusted(Setup::stdlib(), &text);

    assert_eq!(run_hints(&mut s, &main), ["= (timed out)"], "{text}");
    assert!(started.elapsed().as_secs() < 30, "{text}");
}

#[test]
fn a_program_that_writes_without_end_is_stopped() {
    let text = constant(flooding());
    let (mut s, main) = trusted(Setup::stdlib(), &text);

    assert_eq!(run_hints(&mut s, &main), ["= (too much output)"], "{text}");
}

/// How many times the program that appends to `marker` was started.
fn starts(marker: &std::path::Path) -> usize {
    std::fs::read_to_string(marker).unwrap().lines().count()
}

#[test]
fn quick_edits_start_the_program_once() {
    let dir = TempDir::new("run-process-debounce");
    let marker = dir.join("starts");
    let text = constant(&marking(&marker));
    let (mut s, mut main) = trusted(Setup::stdlib(), &text);

    // Edits that arrive before anything asks for the hints are one check.
    for version in 2..8 {
        s.replace(&mut main, &format!("{text}// edit {version}\n"));
    }

    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{}", main.text());
    assert_eq!(starts(&marker), 1);

    // An edit inside the body of another procedure leaves it alone.
    s.change(
        &mut main,
        &[Change {
            marked: "main :: () {|}",
            new: " x := 1; ",
        }],
    );
    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{}", main.text());
    assert_eq!(starts(&marker), 1);

    // A comment, or a declaration the run does not mention, is a fresh check that leaves it alone.
    let again = format!("// a new comment\n{text}\nunrelated :: 3;\n");

    s.replace(&mut main, &again);
    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{again}");

    let hover = s.hover(&main, "#run").text;

    assert!(hover.contains("Ran `"), "{again}: {hover}");
    assert_eq!(starts(&marker), 1);

    // One that changes it does.
    s.replace(&mut main, &text.replace("echo hi", "echo ho"));
    assert_eq!(run_hints(&mut s, &main), ["= \"ho\""], "{}", main.text());
    assert_eq!(starts(&marker), 2);
}

#[test]
fn what_a_program_answered_is_kept_until_runs_are_turned_on_again() {
    let dir = TempDir::new("run-process-kept");
    let marker = dir.join("starts");
    let text = constant(&marking(&marker));
    let (mut s, mut main) = trusted(Setup::stdlib(), &text);

    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{text}");

    // What is remembered is the process's: another session leaves it alone.
    drop(Setup::stdlib().settings(run_in_editor(false)).start());
    s.replace(&mut main, &format!("// a comment\n{text}"));
    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{}", main.text());
    assert_eq!(starts(&marker), 1);

    // Turned off and on again, the program is asked anew.
    s.configure(run_in_editor(false));
    s.configure(run_in_editor(true));
    assert_eq!(run_hints(&mut s, &main), ["= \"hi\""], "{}", main.text());
    assert_eq!(starts(&marker), 2);
}
