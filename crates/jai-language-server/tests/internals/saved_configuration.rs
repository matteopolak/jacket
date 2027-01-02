//! The lints in hand are kept over a watcher event for unchanged settings.

use jai_language_server::{DiagnosticCode, Session, Stage};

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
