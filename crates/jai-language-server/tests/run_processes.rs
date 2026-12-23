//! A `#run` in a trusted workspace starts real programs, and shows what they answered. An
//! untrusted workspace, or one that turned `compileTime.runInEditor` off, does not.
// Ours: regression tests for `#run` hints that start processes in the editor.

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
    let dir = project("run-process-echo", &[("main.jai", &text)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, text.clone()).unwrap();
    assert_eq!(run_hints(&s, &uri, 10), ["= \"hi\""]);

    let hover = s
        .hover(&uri, test_support::lsp::at(&text, "#run"))
        .unwrap()
        .expect("a hover on the #run");
    let hover = format!("{hover:?}");

    assert!(
        hover.contains("Ran `") && hover.contains("echo hi") && hover.contains(" at "),
        "{hover}"
    );
}

#[test]
fn an_untrusted_workspace_starts_nothing() {
    let dir = project("run-process-untrusted", &[]);
    let marker = dir.join("starts");
    let text = constant(&marking(&marker));
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    std::fs::write(dir.join("main.jai"), &text).unwrap();
    s.set_trusted(false);
    s.open(uri.clone(), 1, text).unwrap();
    assert!(!run_hints(&s, &uri, 10).contains(&"= \"hi\"".to_string()));
    assert!(!marker.exists());
}

#[test]
fn with_the_setting_off_a_run_needs_the_build() {
    let text = constant("echo hi");
    let dir = project("run-process-off", &[("main.jai", &text)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.set_run_in_editor(false);
    s.open(uri.clone(), 1, text).unwrap();
    assert_eq!(
        run_hints(&s, &uri, 10),
        ["= (needs the build: starts a process)"]
    );
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let text = constant(hanging());
    let dir = project("run-process-hang", &[("main.jai", &text)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();
    let started = std::time::Instant::now();

    s.open(uri.clone(), 1, text).unwrap();
    assert_eq!(run_hints(&s, &uri, 10), ["= (timed out)"]);
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn a_program_that_writes_without_end_is_stopped() {
    let text = constant(flooding());
    let dir = project("run-process-flood", &[("main.jai", &text)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, text).unwrap();
    assert_eq!(run_hints(&s, &uri, 10), ["= (too much output)"]);
}

#[test]
fn quick_edits_start_the_program_once() {
    let dir = project("run-process-debounce", &[]);
    let marker = dir.join("starts");
    let text = constant(&marking(&marker));
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    std::fs::write(dir.join("main.jai"), &text).unwrap();
    s.open(uri.clone(), 1, text.clone()).unwrap();

    // Edits that arrive before anything asks for the hints are one check.
    for version in 2..8 {
        replace(&mut s, &uri, version, &format!("{text}// edit {version}\n"));
    }

    assert_eq!(run_hints(&s, &uri, 12), ["= \"hi\""]);
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);

    // An edit inside the body of another procedure leaves it alone.
    let at = Position {
        line: text.lines().count() as u32 - 1,
        character: 12,
    };

    s.change(
        &uri,
        9,
        &[TextChange {
            range: Some(Range {
                start: at,
                end: at,
            }),
            range_length: None,
            text: " x := 1; ".into(),
        }],
    )
    .unwrap();
    assert_eq!(run_hints(&s, &uri, 12), ["= \"hi\""]);
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);

    // A comment, or a declaration the run does not mention, is a fresh check that leaves it alone.
    replace(
        &mut s,
        &uri,
        11,
        &format!("// a new comment\n{text}\nunrelated :: 3;\n"),
    );
    assert_eq!(run_hints(&s, &uri, 14), ["= \"hi\""]);

    let again = format!("// a new comment\n{text}\nunrelated :: 3;\n");
    let hover = s
        .hover(&uri, test_support::lsp::at(&again, "#run"))
        .unwrap()
        .expect("a hover on the #run");

    assert!(format!("{hover:?}").contains("Ran `"), "{hover:?}");
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);

    // One that changes it does.
    replace(&mut s, &uri, 12, &text.replace("echo hi", "echo ho"));
    assert_eq!(run_hints(&s, &uri, 12), ["= \"ho\""]);
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 2);
}

#[test]
fn what_a_program_answered_is_kept_until_runs_are_turned_on_again() {
    let dir = project("run-process-kept", &[]);
    let marker = dir.join("starts");
    let text = constant(&marking(&marker));
    let uri = uri_of(&dir.join("main.jai"));
    let starts = || std::fs::read_to_string(&marker).unwrap().lines().count();
    let mut s = session();

    std::fs::write(dir.join("main.jai"), &text).unwrap();
    s.open(uri.clone(), 1, text.clone()).unwrap();
    assert_eq!(run_hints(&s, &uri, 10), ["= \"hi\""]);

    // What is remembered is the process's: another session leaves it alone.
    session().set_run_in_editor(false);
    replace(&mut s, &uri, 2, &format!("// a comment\n{text}"));
    assert_eq!(run_hints(&s, &uri, 12), ["= \"hi\""]);
    assert_eq!(starts(), 1);

    // Turned off and on again, the program is asked anew.
    s.set_run_in_editor(false);
    s.set_run_in_editor(true);
    assert_eq!(run_hints(&s, &uri, 12), ["= \"hi\""]);
    assert_eq!(starts(), 2);
}
