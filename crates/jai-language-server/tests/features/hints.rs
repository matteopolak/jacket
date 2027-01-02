//! Inlay hints over text that no longer parses.
use test_support::lsp::server::Setup;

#[test]
fn a_hint_kept_over_a_syntax_error_inserts_where_it_is_shown() {
    let text = "N :: 1 + 2;\nmain :: () {\n    x := N;\n}\n";
    let (mut server, mut main) = Setup::stdlib().open(text);
    let _ = server.inlay_hints(&main);
    let broken = format!("\n\n{text}(\n");

    server.replace(&mut main, &broken);

    let hints = server.inlay_hint_edits(&main);

    assert!(
        hints.iter().any(|(_, edit)| edit.is_some()),
        "{broken}\n{hints:?}"
    );

    for (position, edit) in &hints {
        if let Some(edit) = edit {
            assert_eq!(edit.range.start, *position, "{broken}\n{hints:?}");
        }
    }
}
