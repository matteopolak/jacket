//! The lens over each `#insert` and the address of the text it generated.
use jai_language_server::Position;
use test_support::lsp::server::Setup;

use super::PROGRAM;

#[test]
fn a_lens_over_each_insert_shows_the_generated_code() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let lenses = server.code_lenses(&main);
    let lens = lenses
        .iter()
        .find(|l| l.title.contains("generated code"))
        .expect("a lens over the #insert");

    assert_eq!(lens.title, "Show generated code (1 line)");
    assert_eq!(lens.range.start, main.position("#insert"));
    assert_eq!(lens.command, "jai.showExpansion");

    // The lens opens the document the debugger names the same text by.
    let position: Position = serde_json::from_value(lens.arguments[0]["position"].clone()).unwrap();
    let expansion = server.expansion(&main, position).expect("an expansion");

    assert_eq!(expansion.text, "inserted := 40 + 2;");
    assert_eq!(
        jaic::generated::parse(&expansion.uri).map(|site| (site.line, site.character)),
        Some((14, 4))
    );
}

#[test]
fn a_lens_over_an_insert_the_compile_has_not_made_says_so() {
    let broken = "main :: () {\n    #insert missing_name;\n}\n";
    let (mut server, main) = Setup::stdlib().open(broken);
    let titles: Vec<String> = server
        .code_lenses(&main)
        .into_iter()
        .map(|l| l.title)
        .collect();

    assert!(
        titles.contains(&"Generated code not available yet".to_string()),
        "{titles:?}"
    );
}
