//! Independent language/IDE regression: module-qualified declarations retain identity.
//! No replaced-stdlib implementation or convenience API is the expected answer.
use jai_language_server::Position;
use test_support::lsp::at;
use test_support::lsp::server::{Diagnostic, Doc, Expect::Lacks, Server, Setup};

const MODULE: &str = "Item :: struct { field: int; }\nseed :: 41;\nscalar :: seed + 1;\naggregate :: Item.{scalar};\nstate: Item;\nNumber :: s32;\ncallback :: (status: s32) {}\n#scope_file\nsecret :: 99;\n";
const SOURCE: &str = "Data :: #import \"Values\";\nAlias :: Data;\nmain :: () {\n    first := Data.scalar;\n    second := Alias.aggregate;\n    third := Data.state;\n    number: Data.Number;\n    result := second.field;\n    Data.callback(1);\n}\n";

fn session() -> Server {
    Setup::virtual_modules(&[
        ("modules/Values/module.jai", MODULE),
        ("modules/Other/module.jai", "scalar :: 7;\n"),
    ])
    .start()
}

/// Whether one of `found` is an error whose message has `needle`.
fn has_error(found: &[Diagnostic], needle: &str) -> bool {
    found
        .iter()
        .any(|d| d.severity == 1 && d.message.contains(needle))
}

#[test]
fn failed_identifier_does_not_become_a_literal_members_definition() {
    let source = "bad :: missing;\nmain :: () { failed := bad; length := \"abc\".count; }\n";
    let mut s = session();
    let main = s.open("main.jai", source);
    let errors = s.diagnostics(&main);

    assert!(has_error(&errors, "missing"), "{source}: {errors:?}");
    let definitions = s.definition(&main, "count;");

    assert!(
        definitions.is_empty(),
        "a builtin string count has no source declaration; a failed entity must not leak: \
         {definitions:?}\n{source}"
    );
}

#[test]
fn qualified_private_name_remains_an_error_without_a_fabricated_target() {
    let source = SOURCE.replace("Data.scalar", "Data.secret");
    let mut s = session();
    let main = s.open("main.jai", &source);
    let errors = s.diagnostics(&main);

    assert!(has_error(&errors, "secret"), "{source}: {errors:?}");
    assert_eq!(s.definition(&main, "secret;"), [], "{source}");
    let definitions = s.definition(&main, "aggregate;");

    assert_eq!(definitions.len(), 1, "{source}: {definitions:?}");
    assert_eq!(
        definitions[0].range.start,
        at(MODULE, "aggregate ::"),
        "{source}"
    );
}

#[test]
fn same_named_values_in_different_modules_follow_the_actual_lookup() {
    let source = "Left :: #import \"Values\";\nRight :: #import \"Other\";\nmain :: () { first := Left.scalar; second := Right.scalar; }\n";
    let mut s = session();
    let main = s.open("main.jai", source);

    for (usage, path, declaration) in [
        ("scalar; second", "Values", at(MODULE, "scalar ::")),
        (
            "scalar; }",
            "Other",
            Position {
                line: 0,
                character: 0,
            },
        ),
    ] {
        let definitions = s.definition(&main, usage);

        assert_eq!(definitions.len(), 1, "{usage}: {definitions:?}\n{source}");
        assert_eq!(
            definitions[0].uri,
            s.uri(&format!("modules/{path}/module.jai")),
            "{usage}\n{source}"
        );
        assert_eq!(definitions[0].range.start, declaration, "{usage}\n{source}");
    }
}

fn assert_definitions(s: &mut Server, doc: &Doc) {
    let text = doc.text();

    for (usage, declaration) in [
        ("scalar;", "scalar ::"),
        ("aggregate;", "aggregate ::"),
        ("state;", "state:"),
        ("Number;", "Number ::"),
        ("field;", "field:"),
        ("callback(1)", "callback ::"),
    ] {
        let definitions = s.definition(doc, usage);

        assert_eq!(definitions.len(), 1, "{usage}: {definitions:?}\n{text}");
        assert_eq!(
            definitions[0].uri,
            s.uri("modules/Values/module.jai"),
            "{usage}\n{text}"
        );
        assert_eq!(
            definitions[0].range.start,
            at(MODULE, declaration),
            "{usage}\n{text}"
        );
        s.hover(doc, usage)
            .check(&[Lacks("Source syntax declaration")]);
    }
}

#[test]
fn qualified_scalar_aggregate_variable_and_type_alias_keep_their_declarations() {
    let mut s = session();
    let mut main = s.open("main.jai", SOURCE);
    let found = s.diagnostics(&main);

    assert!(found.iter().all(|d| d.severity != 1), "{SOURCE}: {found:?}");
    assert_definitions(&mut s, &main);
    let damaged = SOURCE.replace("    first", "    broken := (\n    first");

    s.replace(&mut main, &damaged);
    assert_definitions(&mut s, &main);
    s.replace(&mut main, SOURCE);
    assert_definitions(&mut s, &main);
}
