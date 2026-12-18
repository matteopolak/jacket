//! The lens over each `#insert` and the address of the text it generated.
use jai_language_server::Position;

use super::{PROGRAM, at_nth, session, uri};

#[test]
fn a_lens_over_each_insert_shows_the_generated_code() {
    let mut s = session();

    s.open(uri(), 1, PROGRAM.into()).unwrap();
    let lenses = s.code_lenses(&uri()).unwrap();
    let lens = lenses
        .iter()
        .find(|l| l.command.title.contains("generated code"))
        .expect("a lens over the #insert");

    assert_eq!(lens.command.title, "Show generated code (1 line)");
    assert_eq!(lens.range.start, at_nth(PROGRAM, "#insert", 0, 0));
    assert_eq!(lens.command.command, "jai.showExpansion");

    // The lens opens the document the debugger names the same text by.
    let position: Position =
        serde_json::from_value(lens.command.arguments[0]["position"].clone()).unwrap();
    let expansion = s.expansion(&uri(), position).unwrap().unwrap();

    assert_eq!(expansion.text, "inserted := 40 + 2;");
    assert_eq!(
        jaic::generated::parse(&expansion.uri).map(|site| (site.line, site.character)),
        Some((14, 4))
    );
}

#[test]
fn a_lens_over_an_insert_the_compile_has_not_made_says_so() {
    let mut s = session();
    let broken = "main :: () {\n    #insert missing_name;\n}\n";

    s.open(uri(), 1, broken.into()).unwrap();
    let titles: Vec<String> = s
        .code_lenses(&uri())
        .unwrap()
        .into_iter()
        .map(|l| l.command.title)
        .collect();

    assert!(
        titles.contains(&"Generated code not available yet".to_string()),
        "{titles:?}"
    );
}
