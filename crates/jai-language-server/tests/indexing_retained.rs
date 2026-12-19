//! Ours: indexing a project's programs keeps no compile of a program no open file belongs to, so
//! what the server holds after indexing does not grow with the number of programs.
use std::sync::mpsc::channel;

use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

/// More than the size under which a compile counts as small, so each program's is kept like a
/// large program's.
const PADDING: usize = (1 << 20) + (1 << 16);

fn send(json: &mut JsonSession, message: &Value) {
    json.handle_json(&message.to_string()).unwrap();
}

fn kept_after_indexing(programs: usize, workers: bool) -> (usize, usize) {
    let shared = format!(
        "// {}\nshared :: () -> int {{ return 1; }}\n",
        "x".repeat(PADDING)
    );
    let names: Vec<String> = (0..programs).map(|n| format!("p{n}.jai")).collect();
    let entries: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
    let manifest = format!("[project]\nentry = [{}]\n", entries.join(", "));
    let own: Vec<String> = (0..programs)
        .map(|n| format!("#load \"shared.jai\";\nmain :: () {{ x := shared() + {n}; }}\n"))
        .collect();
    let mut files: Vec<(&str, &str)> = vec![("jacket.toml", &manifest), ("shared.jai", &shared)];

    for (name, text) in names.iter().zip(&own) {
        files.push((name, text));
    }

    let dir = project(&format!("retained-{programs}"), &files);
    let mut json = JsonSession::new(Limits::default(), environment());
    let (wake, landed) = channel::<()>();

    if workers {
        json.compile_on_workers(std::sync::Arc::new(move || {
            let _ = wake.send(());
        }));
    }

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": {}}},
            "initializationOptions": {"indexing": "programs"},
            "workspaceFolders": [{"uri": uri_of(&dir).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    // Indexing is over when the scan is done, every program is checked and linted, and no
    // worker has a compile or lints in hand. Until then, do the work there is, or wait for a
    // worker to say something landed.
    loop {
        if json.indexing_finished() {
            break;
        }

        if json.has_background_work() && !json.background_waits_for_workers() {
            json.background_work().unwrap();

            // A thread (the scan, a parse) may be the one the work waits for: let it run.
            std::thread::yield_now();
        } else {
            landed.recv().expect("a worker wakes the loop");
            json.compiles_landed().unwrap();
        }
    }

    json.compile_counts()
}

#[test]
fn indexed_programs_leave_no_compile_behind() {
    let (made, kept) = kept_after_indexing(3, false);

    assert!(made >= 3, "every program is compiled: {made}");
    assert_eq!(
        kept, 0,
        "no open file belongs to a program, so none is kept"
    );
}

#[test]
fn indexed_programs_leave_no_compile_behind_on_workers() {
    let (made, kept) = kept_after_indexing(3, true);

    assert!(made >= 3, "every program is compiled: {made}");
    assert_eq!(
        kept, 0,
        "no open file belongs to a program, so none is kept"
    );
}
