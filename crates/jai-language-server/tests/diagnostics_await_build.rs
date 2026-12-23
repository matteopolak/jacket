//! An open file that a build may own gets no diagnostics of its own while that build is still
//! being run: checked alone it would show errors that vanish once the build claims it.
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use jai_language_server::{Environment, JsonSession, Limits};
use jaic::sema::NativeFs;
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

use super::completion_pending_compile::{Gate, HeldFs};

/// `HELPER` is declared by `main.jai`, so this compiles only as part of the program.
const SCRIPT: &str = "script :: () { x := HELPER; }\n";

fn build(added: &[&str], after: &str) -> String {
    let added: String = added
        .iter()
        .map(|file| format!("    add_build_file(tprint(\"%{file}\", #filepath), w);\n"))
        .collect();

    format!(
        "#import \"Basic\";\n#import \"Compiler\";\n#load \"gate.jai\";\n#run build();\n{after}\n\
         build :: () {{\n    w := compiler_create_workspace(\"app\");\n    \
         options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
         set_build_options(options, w);\n    compiler_begin_intercept(w);\n{added}    \
         while true {{\n        message := compiler_wait_for_message();\n        \
         if message.kind == .COMPLETE break;\n    }}\n    compiler_end_intercept(w);\n}}\n"
    )
}

struct Editor {
    json: JsonSession,
    fs: Arc<HeldFs<NativeFs>>,
    _dir: test_support::TempDir,
    landed: Receiver<()>,
    script: String,
    /// Every publication of the script's diagnostics: its version and each one's code, or
    /// message for an error.
    published: Vec<(i64, Vec<String>)>,
}

impl Editor {
    /// Opens the script of a project whose build is `build`, held until `finish`.
    fn open(build: &str) -> Editor {
        let editor = Editor::open_as(build, json!({}));

        // The publication starts the build.
        editor.fs.wait_until_entered();
        editor
    }

    /// `open` with a client that has `capabilities`.
    fn open_as(build: &str, capabilities: Value) -> Editor {
        let dir = project(
            "await-build",
            &[
                ("jacket.toml", "[project]\nentry = [\"build.jai\"]\n"),
                ("build.jai", build),
                ("gate.jai", ""),
                ("main.jai", "HELPER :: 1;\nmain :: () {}\n"),
                ("script.jai", SCRIPT),
            ],
        );
        let fs = Arc::new(HeldFs {
            files: NativeFs,
            held: "gate.jai",
            every: true,
            gate: Mutex::<Gate>::default(),
            changed: Condvar::new(),
        });
        let environment = Environment {
            fs: fs.clone(),
            ..environment()
        };
        let mut json = JsonSession::new(Limits::default(), environment);
        let (wake, landed) = channel();

        json.compile_on_workers(Arc::new(move || {
            let _ = wake.send(());
        }));
        json.defer_compiles(true);
        json.defer_publications(true);
        let script = uri_of(&dir.path().join("script.jai")).as_str().to_string();
        let root = uri_of(dir.path()).as_str().to_string();
        let mut editor = Editor {
            json,
            fs,
            _dir: dir,
            landed,
            script,
            published: Vec::new(),
        };

        editor.send(
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": capabilities,
            "workspaceFolders": [{"uri": root, "name": "w"}]}}),
        );
        editor.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
        let uri = editor.script.clone();

        editor.send(
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": SCRIPT}}}),
        );
        editor.publish();
        editor
    }

    fn send(&mut self, message: Value) {
        let out = self.json.handle_json(&message.to_string()).unwrap();

        self.note(out);
    }

    fn note(&mut self, messages: Vec<String>) {
        for message in messages {
            let message: Value = serde_json::from_str(&message).unwrap();

            if message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == self.script
            {
                let found = message["params"]["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|d| {
                        let said = if d["severity"] == 1 {
                            &d["message"]
                        } else {
                            &d["code"]
                        };

                        said.as_str().map(str::to_owned)
                    })
                    .collect();

                self.published
                    .push((message["params"]["version"].as_i64().unwrap(), found));
            }
        }
    }

    /// What the server's loop does when input is quiet: publish, once no parse is in flight.
    fn publish(&mut self) {
        while self.json.parsing() {
            self.landed
                .recv_timeout(Duration::from_secs(60))
                .expect("the parse lands");
            let out = self.json.compiles_landed().unwrap();

            self.note(out);
        }

        let out = self.json.flush_publications_unless_interrupted().unwrap();

        self.note(out);
    }

    /// Lets the build run and takes in everything that follows.
    fn finish(&mut self) {
        self.fs.release();

        for _ in 0..200 {
            if !self.json.compiles_waiting() && !self.json.publications_pending() {
                return;
            }

            if self.json.compiles_waiting() {
                let _ = self.landed.recv_timeout(Duration::from_secs(60));
            }

            let out = self.json.compiles_landed().unwrap();

            self.note(out);
            self.publish();
        }

        panic!("the compiles never ended: {:?}", self.published);
    }

    /// Whether any publication said the script has no `HELPER`.
    fn unknown_name_shown(&self) -> bool {
        self.published
            .iter()
            .flat_map(|(_, found)| found)
            .any(|said| said.contains("HELPER"))
    }

    /// Whether the last publication says no program holds the script.
    fn told_it_is_in_no_program(&self) -> bool {
        self.published
            .last()
            .is_some_and(|(_, found)| found.iter().any(|said| said == "not-in-program"))
    }
}

#[test]
fn a_script_the_build_claims_never_shows_errors_of_its_own() {
    let mut editor = Editor::open(&build(&["main.jai", "script.jai"], ""));

    assert!(editor.published.is_empty(), "{:?}", editor.published);
    editor.finish();
    assert!(!editor.unknown_name_shown(), "{:?}", editor.published);
    assert!(!editor.published.is_empty(), "it is published in the end");
}

#[test]
fn an_edit_while_the_build_runs_is_checked_with_the_build() {
    let mut editor = Editor::open(&build(&["main.jai", "script.jai"], ""));
    let uri = editor.script.clone();

    editor.send(
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
        "textDocument": {"uri": uri, "version": 2},
        "contentChanges": [{"text": format!("{SCRIPT}other :: () {{ y := HELPER; }}\n")}]}}),
    );
    editor.publish();
    editor.finish();
    assert!(!editor.unknown_name_shown(), "{:?}", editor.published);
    assert_eq!(editor.published.last().map(|p| p.0), Some(2));
}

#[test]
fn a_script_the_build_does_not_claim_is_told_so_afterwards() {
    let mut editor = Editor::open(&build(&["main.jai"], ""));

    assert!(editor.published.is_empty(), "{:?}", editor.published);
    editor.finish();
    assert!(editor.told_it_is_in_no_program(), "{:?}", editor.published);
}

#[test]
fn a_script_of_a_build_that_fails_is_told_so_afterwards() {
    let mut editor = Editor::open(&build(&[], "#run no_such_procedure();"));

    assert!(editor.published.is_empty(), "{:?}", editor.published);
    editor.finish();
    assert!(editor.told_it_is_in_no_program(), "{:?}", editor.published);
}

#[test]
fn a_pull_waits_for_the_build() {
    let mut editor = Editor::open_as(
        &build(&["main.jai", "script.jai"], ""),
        json!({"textDocument": {"diagnostic": {}}}),
    );
    let uri = editor.script.clone();
    let pull = json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic",
        "params": {"textDocument": {"uri": uri}}});
    let answered = |out: &[String]| {
        out.iter()
            .map(|m| serde_json::from_str::<Value>(m).unwrap())
            .find(|m| m["id"] == 2)
    };
    let mut answer = answered(&editor.json.handle_json(&pull.to_string()).unwrap());

    // The pull starts the build, once the document is parsed and the workspace's files are
    // scanned: each is done on a thread that wakes the server's loop, which retries the pull.
    while answer.is_none() && !editor.json.compiles_waiting() {
        // Its wake may have been taken already: then there is nothing to wait for.
        let _ = editor.landed.recv_timeout(Duration::from_millis(10));

        answer = answered(&editor.json.compiles_landed().unwrap());
    }

    editor.fs.wait_until_entered();
    assert_eq!(answer, None, "answered while the build runs");
    editor.fs.release();

    while answer.is_none() {
        editor
            .landed
            .recv_timeout(Duration::from_secs(60))
            .expect("the build and what waits for it land");
        answer = answered(&editor.json.compiles_landed().unwrap());
    }

    let answer = answer.unwrap();

    let items = answer["result"]["items"].to_string();

    assert!(!items.contains("HELPER"), "{answer}");
}
