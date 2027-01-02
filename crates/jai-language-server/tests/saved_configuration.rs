//! Saved settings stay active through unfinished and discarded edits.
use jai_language_server::{DiagnosticCode, JsonSession, Limits, Session, Stage};
use serde_json::{Value, json};
use test_support::lsp::server::{Diagnostic, Setup};

/// The severity of the `unused_variable` diagnostic (1 an error, 2 a warning).
fn unused(diagnostics: &[Diagnostic]) -> Option<u8> {
    diagnostics
        .iter()
        .find(|d| d.code == "unused_variable")
        .map(|d| d.severity)
}

#[test]
fn valid_changes_wait_for_save_and_unsaved_edits_are_discarded() {
    let dir = test_support::lsp::project(
        "saved-config-close",
        &[
            ("main.jai", "main :: () {x:=1;}"),
            ("jacket.toml", "[lint.rules]\nunused_variable=\"deny\"\n"),
        ],
    );
    let mut server = Setup::stdlib().workspace_at(dir.path()).start();
    let mut config = server.open("jacket.toml", "[lint.rules]\nunused_variable=\"allow\"\n");
    let main = server.open_disk("main.jai");

    assert_eq!(
        unused(&server.diagnostics(&main)),
        Some(1),
        "opening an unsaved buffer must retain disk settings"
    );
    server.save(&config);
    assert_eq!(unused(&server.diagnostics(&main)), None);
    // Model the disk write done by the editor when saving, then begin another edit.
    std::fs::write(
        dir.join("jacket.toml"),
        "[lint.rules]\nunused_variable=\"allow\"\n",
    )
    .unwrap();
    server.replace(&mut config, "[lint.rules]\nunused_variable=\"deny\"\n");
    assert_eq!(unused(&server.diagnostics(&main)), None);
    server.close(config);
    assert_eq!(unused(&server.diagnostics(&main)), None);
}

fn send(s: &mut JsonSession, value: Value) -> Vec<Value> {
    s.handle_json(&value.to_string())
        .unwrap()
        .iter()
        .map(|t| serde_json::from_str(t).unwrap())
        .collect()
}

fn warnings(messages: &[Value]) -> usize {
    messages
        .iter()
        .filter(|m| m["method"] == "window/showMessage")
        .count()
}

#[test]
fn save_and_watcher_notifications_publish_the_problem_without_a_popup() {
    let dir = test_support::lsp::project(
        "saved-config-watcher",
        &[
            ("main.jai", "main :: () {}"),
            ("jacket.toml", "[project]\n"),
        ],
    );
    let mut s = JsonSession::new(Limits::default(), test_support::lsp::environment());
    let init = send(
        &mut s,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":test_support::lsp::uri_of(&dir).as_str()}}),
    );

    assert_eq!(
        init[0]["result"]["capabilities"]["textDocumentSync"]["save"],
        true
    );
    let config = test_support::lsp::uri_of(&dir.join("jacket.toml"))
        .as_str()
        .to_string();
    let main = test_support::lsp::uri_of(&dir.join("main.jai"))
        .as_str()
        .to_string();

    for (uri, language, text) in [
        (&main, "jai", "main :: () {}"),
        (&config, "toml", "[project]\n"),
    ] {
        send(
            &mut s,
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":language,"version":1,"text":text}}}),
        );
    }

    let out = send(
        &mut s,
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":config,"version":2},"contentChanges":[{"text":"import-path ="}]}}),
    );

    assert_eq!(warnings(&out), 0);
    std::fs::write(dir.join("jacket.toml"), "import-path =").unwrap();
    let save = json!({"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{"uri":config}}});
    let watch = json!({"jsonrpc":"2.0","method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":config,"type":2}]}});
    let problems = |messages: &[Value]| {
        messages
            .iter()
            .filter(|m| {
                m["method"] == "textDocument/publishDiagnostics"
                    && m["params"]["uri"] == config
                    && m["params"]["diagnostics"]
                        .as_array()
                        .is_some_and(|d| !d.is_empty())
            })
            .count()
    };
    let saved = send(&mut s, save.clone());

    assert_eq!((warnings(&saved), problems(&saved)), (0, 1));
    assert_eq!(warnings(&send(&mut s, watch.clone())), 0);
    assert_eq!(warnings(&send(&mut s, save)), 0);
    assert_eq!(warnings(&send(&mut s, watch)), 0);
}


#[test]
fn saving_settings_replaces_the_lints_the_workspace_pass_made_under_the_old_ones() {
    let dir = test_support::lsp::project(
        "saved-config-workspace-lints",
        &[
            ("main.jai", "main :: () {x:=1;}"),
            ("jacket.toml", "[lint.rules]\n"),
        ],
    );
    let mut server = Setup::stdlib()
        .capabilities(json!({ "textDocument": { "diagnostic": {} } }))
        .workspace_at(dir.path())
        .start();
    let main = server.open_disk("main.jai");
    let mut config = server.open_disk("jacket.toml");

    assert_eq!(unused(&server.pull_diagnostics(&main)), Some(2));

    // The workspace pass takes the program's snapshot, lints included.
    server.background();

    let allowed = "[lint.rules]\nunused_variable=\"allow\"\n";

    server.replace(&mut config, allowed);
    assert_eq!(unused(&server.pull_diagnostics(&main)), Some(2));
    std::fs::write(dir.join("jacket.toml"), allowed).unwrap();
    server.save(&config);
    assert_eq!(unused(&server.pull_diagnostics(&main)), None);
}

#[test]
fn opening_the_settings_file_they_were_read_from_keeps_the_lints_in_hand() {
    let text = "main :: () {\n    ready := true;\n    if ready == true print(\"ready\\n\");\n}\n";
    let dir = test_support::lsp::project(
        "open-settings-keeps-lints",
        &[("main.jai", text), ("jacket.toml", "[lint.rules]\n")],
    );
    let mut server = Setup::stdlib().workspace_at(dir.path()).start();
    let main = server.open_disk("main.jai");
    let compares =
        |diagnostics: Vec<Diagnostic>| diagnostics.iter().any(|d| d.code == "bool_comparison");

    assert!(compares(server.diagnostics(&main)));
    // What is published first after a change: the lints of the text before it, carried.
    let config = server.open("jacket.toml", "[lint.rules]\n");

    assert!(
        compares(server.compiled_diagnostics(&main)),
        "opening the file the settings came from"
    );
    server.close(config);
    assert!(
        compares(server.compiled_diagnostics(&main)),
        "closing it unchanged"
    );
}

/// A watcher notification for a settings file whose text on disk is the text the lints were made
/// under (the echo of a save, or a late event for an earlier write) changes nothing: the lints
/// carried for the next publication stay.
#[test]
fn a_watcher_event_for_unchanged_settings_keeps_the_lints_in_hand() {
    let text = "main :: () {\n    ready := true;\n    if ready == true print(\"ready\\n\");\n}\n";
    let settings = "[lint.rules]\n";
    let dir = test_support::lsp::project(
        "watcher-unchanged-settings",
        &[("main.jai", text), ("jacket.toml", settings)],
    );
    let mut s = test_support::lsp::session();

    s.set_workspace_folders(vec![dir.to_path_buf()]);
    let config = test_support::lsp::uri_of(&dir.join("jacket.toml"));
    let main = test_support::lsp::uri_of(&dir.join("main.jai"));
    let at_compile = |s: &Session| {
        s.diagnostics_at(&main, Stage::Compile)
            .unwrap()
            .iter()
            .any(|d| d.code == DiagnosticCode::rule("bool_comparison"))
    };

    s.open(main.clone(), 1, text.into()).unwrap();
    assert!(
        s.diagnostics(&main)
            .unwrap()
            .iter()
            .any(|d| d.code == DiagnosticCode::rule("bool_comparison"))
    );
    s.open(config.clone(), 1, settings.into()).unwrap();
    s.saved_file_changed(&dir.join("jacket.toml"), false);
    assert!(at_compile(&s), "a watcher event for the text already read");
    s.save(&config).unwrap();
    assert!(at_compile(&s), "a save of the text already read");
}
