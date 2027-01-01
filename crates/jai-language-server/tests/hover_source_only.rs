//! A declaration quoted without type information is cut by what it writes, not by its layout.
use test_support::lsp::server::Setup;

/// The hover on a declaration of `big`, answered before anything was compiled, so it is the
/// declaration as written.
fn quoted(text: &str) -> String {
    let (mut server, main) = Setup::lean().defer_compiles().open(text);

    server.hover(&main, "b|ig ::").text
}

fn without_space(text: &str) -> String {
    text.split_whitespace().collect()
}

#[test]
fn blank_lines_do_not_move_where_a_long_declaration_is_cut() {
    let lines: String = (0..60).map(|i| format!("    value{i} := {i};\n")).collect();
    let tight = format!("big :: (heap: *$T) {{\n{lines}}}\n");
    let spaced = tight.replace(";\n", ";\n\n\n");
    let (tight, spaced) = (quoted(&tight), quoted(&spaced));

    assert!(tight.contains("Source syntax declaration"), "{tight}");
    assert!(!tight.contains("value59"), "cut: {tight}");
    assert_eq!(without_space(&tight), without_space(&spaced));
}
