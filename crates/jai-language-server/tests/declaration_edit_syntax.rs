//! A declaration whose new text does not parse is replaced in the kept compile when what the
//! parser does to recover stays inside it, and the edited session answers as one opened on the
//! text. An edit whose damage leaves the declaration checks the program again.
use jai_language_server::DeclarationFallback;

use crate::in_place::{checked_again, in_place};

const MAIN: &str = "#import \"Basic\";\n\
    first :: () -> s64 {\n    return 1;\n}\n\
    twice :: (a: s64) -> s64 {\n    return a * 2;\n}\n\
    other :: () -> s64 {\n    return 7;\n}\n\
    main :: () {\n    print(\"%\\n\", twice(21) + other());\n}\n";

const BODY: &str = "    return a * 2;\n";

#[test]
fn a_half_typed_statement_is_replaced_in_place_and_so_is_what_mends_it() {
    let broken = |body: &str| MAIN.replace(BODY, body);

    in_place(
        "syntax-statement",
        MAIN,
        &[
            broken("    return a * ;\n"),
            broken("    return a * 3;\n"),
            broken("    x := \n    return a;\n"),
            broken("    if a > \n    return a;\n"),
            broken("    print(\"a\", \n    return a;\n"),
            broken("    return a * 2\n"),
            MAIN.to_owned(),
        ],
    );
}

#[test]
fn a_half_typed_header_is_replaced_in_place() {
    in_place(
        "syntax-header",
        MAIN,
        &[
            MAIN.replace("(a: s64) -> s64", "(a: s64 -> s64"),
            MAIN.to_owned(),
            MAIN.replace("(a: s64) -> s64", "(a: s64,, b) -> s64"),
            MAIN.to_owned(),
        ],
    );
}

#[test]
fn a_half_typed_new_declaration_is_added_in_place() {
    let added = |line: &str| MAIN.replace("main :: () {", &format!("{line}\nmain :: () {{"));

    in_place(
        "syntax-added",
        MAIN,
        &[
            added("third :: (a: s64 { return a; }"),
            added("third :: (a: s64) { return a; }"),
            added("third :: 1 +;"),
            added("third :: 1 + 2;"),
            MAIN.to_owned(),
            // The unfinished name takes `main` in with it: both are what the edit replaces.
            added("fourth ::"),
        ],
    );
}

#[test]
fn an_edit_beside_a_declaration_that_stays_broken_is_made_in_place() {
    let broken = MAIN.replace("(a: s64) -> s64", "(a: s64 -> s64");

    in_place(
        "syntax-beside",
        MAIN,
        &[
            broken.clone(),
            broken.replace("other :: () -> s64", "other :: () -> s32"),
            broken.clone(),
            broken.replace("first :: () -> s64", "first :: () -> s32"),
            broken.clone(),
            MAIN.to_owned(),
        ],
    );
}

#[test]
fn damage_that_leaves_the_declaration_checks_the_program_again() {
    use DeclarationFallback::{BesideDeclarations, Syntax};

    for (name, line, reason) in [
        ("syntax-brace", "third :: () {", Syntax),
        // Text that does not lex is not read as code where no declaration is.
        ("syntax-string", "third :: \"abc;", BesideDeclarations),
        ("syntax-comment", "third :: 1; /*", BesideDeclarations),
    ] {
        checked_again(
            name,
            MAIN,
            &MAIN.replace("main :: () {", &format!("{line}\nmain :: () {{")),
            reason,
        );
    }
}

#[test]
fn a_declaration_that_ends_before_its_semicolon_is_an_alias_of_a_procedure() {
    let main = "broken :: () {\n    a := Alias.state;\n}\n\
        Alias :: broken;\n\
        other :: () -> s64 {\n    return 7;\n}\n\
        main :: () {\n    broken();\n}\n";

    // What `broken` reports stays when the alias of it is declared again.
    in_place(
        "syntax-alias",
        main,
        &[
            main.replace("Alias :: broken;", "Alias ::  broken;"),
            main.to_owned(),
        ],
    );
}

#[test]
fn a_declaration_typed_between_two_characters_that_share_their_first_byte() {
    let text = MAIN.replace("main :: () {", "// é\nmain :: () {");

    in_place(
        "syntax-shared-byte",
        &text,
        &[
            text.replace("// é", "// è\nthird :: 3;\n// é"),
            text.clone(),
        ],
    );
}
