//! `using Other;` in an enum body lends `Other`'s names to the enum: every editor answer for a
//! borrowed name is the answer for the member it was borrowed from, and none lands on the
//! `using` line.
use test_support::lsp::server::{Doc, Expect::*, Location, Server, Setup};

const PROGRAM: &str = "\
Colour :: enum {
    Red;
    Green;
}

Shade :: enum {
    using Colour;
    Dark :: Green;
}

main :: () {
    a := Shade.Red;
    b := Colour.Red;
    c := Shade.Green;
}
";

fn open() -> (Server, Doc) {
    Setup::stdlib().open(PROGRAM)
}

/// The line numbers of the locations.
fn lines(found: &[Location]) -> Vec<u32> {
    let mut lines: Vec<u32> = found.iter().map(|l| l.range.start.line).collect();

    lines.sort_unstable();
    lines.dedup();
    lines
}

#[test]
fn go_to_definition_of_a_borrowed_name_reaches_the_original_member() {
    let (mut server, main) = open();
    // `Shade.Red` in `main`: the `Red` after the dot.
    let found = server.definition(&main, "Shade.|Red");

    assert_eq!(lines(&found), [1], "{found:?}");
}

#[test]
fn hover_on_a_borrowed_name_shows_the_original_member() {
    let (mut server, main) = open();

    server
        .hover(&main, "Shade.|Red")
        .check(&[Has("Red"), Lacks("using")]);
}

#[test]
fn a_borrowed_name_used_inside_the_enum_body_leads_to_the_original_member() {
    let (mut server, main) = open();
    let inside = "Dark :: |Green";
    let found = server.definition(&main, inside);

    assert_eq!(lines(&found), [2], "{found:?}");
    server.hover(&main, inside).check(&[Has("Green")]);

    let refs = server.references(&main, inside);

    assert_eq!(lines(&refs), [2, 7, 13], "{refs:?}");
    assert!(
        !lines(&refs).contains(&6),
        "the `using` line is not a use: {refs:?}"
    );
}

#[test]
fn references_to_a_member_include_the_uses_through_the_enum_that_borrowed_it() {
    let (mut server, main) = open();
    let refs = server.references(&main, "    |Red;");

    // The declaration and both uses; the `using` line is not a use of the name.
    assert_eq!(lines(&refs), [1, 11, 12], "{refs:?}");
    // The same from a use through the borrower.
    let from_use = server.references(&main, "Shade.|Red");

    assert_eq!(lines(&from_use), [1, 11, 12], "{from_use:?}");
    assert!(!lines(&from_use).contains(&6), "{from_use:?}");
}

#[test]
fn renaming_a_member_renames_its_borrowed_uses_and_not_the_using_line() {
    let (mut server, main) = open();
    let edits = server.rename(&main, "    |Red;", "Crimson");
    let all: Vec<_> = edits.values().flatten().collect();
    let mut edited: Vec<u32> = all.iter().map(|e| e.range.start.line).collect();

    edited.sort_unstable();
    assert_eq!(edited, [1, 11, 12], "{all:?}");
    // Renaming from the borrowed use reaches the same places.
    let edits = server.rename(&main, "Shade.|Red", "Crimson");
    let total: usize = edits.values().map(Vec::len).sum();

    assert_eq!(total, 3, "{edits:?}");
}

#[test]
fn bare_and_qualified_uses_of_a_member_are_uses_of_the_same_member() {
    let prog = "E :: enum {\n    A;\n    B :: A;\n}\nmain :: () { x := E.A; }\n";
    let (mut server, main) = Setup::stdlib().open(prog);

    for at in ["|A;\n    B", "B :: |A", "E.|A"] {
        let refs = server.references(&main, at);

        assert_eq!(lines(&refs), [1, 2, 4], "{at}: {refs:?}");
    }
}

#[test]
fn renaming_from_a_bare_use_in_the_enum_body_reaches_every_use() {
    let (mut server, main) = open();
    let edits = server.rename(&main, "Dark :: |Green", "Lime");
    let mut edited: Vec<u32> = edits
        .values()
        .flatten()
        .map(|e| e.range.start.line)
        .collect();

    edited.sort_unstable();
    assert_eq!(edited, [2, 7, 13]);
}
