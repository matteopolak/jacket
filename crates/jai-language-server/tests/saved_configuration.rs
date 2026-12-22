//! Saved settings stay active through unfinished and discarded edits.
use jai_language_server::{
    DiagnosticCode, DiagnosticSeverity, DocumentUri, JsonSession, Limits, Session, Stage,
    TextChange,
};
use serde_json::{Value, json};

fn unused(s: &Session, uri: &DocumentUri) -> Option<DiagnosticSeverity> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .find(|d| d.code == DiagnosticCode::rule("unused_variable"))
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
    let mut s = test_support::lsp::session();

    s.set_workspace_folders(vec![dir.to_path_buf()]);
    let config = test_support::lsp::uri_of(&dir.join("jacket.toml"));
    let main = test_support::lsp::uri_of(&dir.join("main.jai"));

    s.open(
        config.clone(),
        1,
        "[lint.rules]\nunused_variable=\"allow\"\n".into(),
    )
    .unwrap();
    s.open(main.clone(), 1, "main :: () {x:=1;}".into())
        .unwrap();
    assert_eq!(
        unused(&s, &main),
        Some(DiagnosticSeverity::Error),
        "opening an unsaved buffer must retain disk settings"
    );
    s.save(&config).unwrap();
    assert_eq!(unused(&s, &main), None);
    // Model the disk write done by the editor when saving, then begin another edit.
    std::fs::write(
        dir.join("jacket.toml"),
        "[lint.rules]\nunused_variable=\"allow\"\n",
    )
    .unwrap();
    s.change(
        &config,
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: "[lint.rules]\nunused_variable=\"deny\"\n".into(),
        }],
    )
    .unwrap();
    assert_eq!(unused(&s, &main), None);
    s.close(&config).unwrap();
    assert_eq!(unused(&s, &main), None);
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
    let mut s = test_support::lsp::session();

    s.set_workspace_folders(vec![dir.to_path_buf()]);
    s.enable_workspace_diagnostics();
    let config = test_support::lsp::uri_of(&dir.join("jacket.toml"));
    let main = test_support::lsp::uri_of(&dir.join("main.jai"));

    s.open(main.clone(), 1, "main :: () {x:=1;}".into())
        .unwrap();
    s.open(config.clone(), 1, "[lint.rules]\n".into()).unwrap();
    assert_eq!(unused(&s, &main), Some(DiagnosticSeverity::Warning));

    // The workspace pass takes the program's snapshot, lints included.
    for _ in 0..100 {
        if !s.indexing_pending() {
            break;
        }

        s.index_workspace();
    }

    let allowed = "[lint.rules]\nunused_variable=\"allow\"\n";

    s.change(
        &config,
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: allowed.into(),
        }],
    )
    .unwrap();
    assert_eq!(unused(&s, &main), Some(DiagnosticSeverity::Warning));
    std::fs::write(dir.join("jacket.toml"), allowed).unwrap();
    s.save(&config).unwrap();
    assert_eq!(unused(&s, &main), None);
}

#[test]
fn opening_the_settings_file_they_were_read_from_keeps_the_lints_in_hand() {
    let text = "main :: () {\n    ready := true;\n    if ready == true print(\"ready\\n\");\n}\n";
    let dir = test_support::lsp::project(
        "open-settings-keeps-lints",
        &[("main.jai", text), ("jacket.toml", "[lint.rules]\n")],
    );
    let mut s = test_support::lsp::session();

    s.set_workspace_folders(vec![dir.to_path_buf()]);
    let config = test_support::lsp::uri_of(&dir.join("jacket.toml"));
    let main = test_support::lsp::uri_of(&dir.join("main.jai"));
    // What a pulling client sees before the lints of an edit are in: the lints of the text
    // before it, carried.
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
    s.open(config.clone(), 1, "[lint.rules]\n".into()).unwrap();
    assert!(at_compile(&s), "opening the file the settings came from");
    s.close(&config).unwrap();
    assert!(at_compile(&s), "closing it unchanged");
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
