//! A user-written polymorphic struct whose body `#insert` builds from a long string argument:
//! hover writes a value's struct type out as its fields under their `///` docs, a field's own
//! hover reads its docs from the inserted text, diagnostics cut the argument short and an inlay
//! hint names the polymorphic struct alone.
use test_support::lsp::server::{Expect, Expect::*, Setup};

const PROGRAM: &str = "Row :: struct ($shape: string) { #insert shape; }

main :: () {
    row: Row(\"/// users.id: bigint, not null\\nid: s64;\\n/// users.email: text, not null\\nemail: string;\\n\");
    wrong: int = row;
    print_id(row.id);
    spot: Spot;
    copy := row;
}

print_id :: (id: s64) {}

Spot :: struct {
    /// Across.
    x: float;
    y: float;
}
";

#[track_caller]
fn check(cursor: &str, expected: &[Expect]) {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server.hover(&main, cursor).check(expected);
}

#[test]
fn hover_shows_the_fields_under_their_docs() {
    check(
        "row: Row",
        &[
            Has(
                "row: Row {\n    /// users.id: bigint, not null\n    id: s64;\n    /// users.email: text, not null\n    email: string;\n}",
            ),
            Lacks("Row(\""),
        ],
    );
}

#[test]
fn a_field_use_shows_the_docs_written_in_the_inserted_text() {
    check("id);", &[Has("id: s64"), Has("users.id: bigint, not null")]);
}

#[test]
fn an_ordinary_struct_value_lists_its_fields() {
    check(
        "spot: Spot",
        &[Has(
            "spot: Spot {\n    /// Across.\n    x: float32;\n    y: float32;\n}",
        )],
    );
}

#[test]
fn diagnostics_cut_the_argument_short() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let messages: Vec<String> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect();

    assert!(
        messages
            .iter()
            .any(|m| m.contains("Row(\"/// users.id: bigint, no…\")")),
        "{messages:?}"
    );
    assert!(
        messages.iter().all(|m| !m.contains("email")),
        "{messages:?}"
    );
}

#[test]
fn an_inlay_hint_names_the_polymorphic_struct_alone() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let hints = server.inlay_hints(&main);
    let line = main.position("copy :=").line;
    let label = hints
        .iter()
        .find(|(position, _)| position.line == line)
        .map(|(_, label)| label.as_str());

    assert_eq!(label, Some(": Row"), "{hints:?}");
}
