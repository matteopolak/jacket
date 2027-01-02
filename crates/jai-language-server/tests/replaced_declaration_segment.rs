//! A declaration replaced in a compile that loads files before it parses the new text.

use jai_language_server::Position;
use test_support::lsp::server::Setup;
use test_support::lsp::{repo_path, stdlib, text_in_range};

use crate::typing_files;

#[test]
fn a_replacement_that_loads_files_first_is_mapped_to_the_source_it_made() {
    let dir = repo_path("tests/lsp/incremental");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let names = ["main.jai", "loaded.jai", "Geometry.jai"];
    let mut server = Setup::environment(typing_files::native_environment(stdlib()))
        .without_auto_import()
        .start();
    let mut docs = names.map(|name| server.open(dir.join(name).to_str().unwrap(), &read(name)));

    for doc in &docs {
        server.diagnostics(doc);
    }

    let main = &mut docs[0];

    // The check of a broken import stops early, so the next replacement still has files to load.
    let broken = read("main.jai").replacen("#import \"Basic\";", "#import \"\"Basic;", 1);

    server.replace(main, &broken);
    server.try_hover(
        main,
        Position {
            line: 2,
            character: 9,
        },
    );
    server.semantic_tokens(main);

    // A debug build checks that every span of the replacement has a place in the text.
    let edited = broken.replacen("b: int) -> int {", "b: int) - int {", 1);

    server.replace(main, &edited);
    let diagnostics = server.diagnostics(main);
    let parse: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == "parser")
        .map(|d| {
            let text = text_in_range(&edited, d.range);

            (d.range.start.line, text, d.message.as_str())
        })
        .collect();

    assert_eq!(
        parse,
        [
            (
                2,
                "#import".to_owned(),
                "expected `;` after `#import`, found `Basic`"
            ),
            (
                58,
                "unused_example".to_owned(),
                "expected `;` after statement, found `{`"
            ),
        ],
        "{edited}"
    );
}
