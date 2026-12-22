//! A name taken twice is edited in the kept compile: the first declaration in the source is the
//! one in the scope and the error is at each later one, whichever of them comes or goes. The
//! edited session answers as one opened on the text.
use jai_language_server::DeclarationFallback;

use crate::in_place::{checked_again, in_place};

const MAIN: &str = "#import \"Basic\";\n\
    first :: 1;\n\
    size :: 10;\n\
    other :: () -> s64 {\n    return 7;\n}\n\
    main :: () {\n    print(\"%\\n\", size + first + other());\n}\n";

/// `MAIN` with `line` ahead of the line that starts with `before`.
fn with(text: &str, before: &str, line: &str) -> String {
    let at = text.find(&format!("\n{before}")).unwrap() + 1;

    format!("{}{line}\n{}", &text[..at], &text[at..])
}

fn without(text: &str, line: &str) -> String {
    assert!(text.contains(&format!("{line}\n")), "{line}");
    text.replacen(&format!("{line}\n"), "", 1)
}

#[test]
fn a_later_declaration_of_a_taken_name_is_added_and_removed_in_place() {
    let twice = with(MAIN, "main ::", "size :: 20;");

    in_place(
        "duplicate-later",
        MAIN,
        &[
            twice.clone(),
            twice.replace("return 7", "return 9"),
            twice.replace("size :: 20;", "size :: \"twenty\";"),
            twice.clone(),
            MAIN.to_owned(),
        ],
    );
}

#[test]
fn taking_out_the_first_declaration_of_a_name_declares_the_next() {
    let three = with(
        &with(MAIN, "main ::", "size :: 20;"),
        "main ::",
        "size :: 30;",
    );
    let two = without(&three, "size :: 10;");

    in_place(
        "duplicate-promoted",
        MAIN,
        &[
            with(MAIN, "main ::", "size :: 20;"),
            three.clone(),
            two.clone(),
            without(&two, "size :: 20;"),
        ],
    );
}

#[test]
fn a_declaration_written_before_one_of_its_name_takes_its_place() {
    let earlier = with(MAIN, "first ::", "size :: \"ten\";");

    in_place(
        "duplicate-earlier",
        MAIN,
        &[
            earlier.clone(),
            earlier.replace("return 7", "return 9"),
            earlier.clone(),
            MAIN.to_owned(),
        ],
    );
}

#[test]
fn a_file_that_opens_with_a_name_taken_twice_is_edited_in_place() {
    let twice = with(MAIN, "main ::", "size :: 20;");

    in_place(
        "duplicate-open",
        &twice,
        &[
            twice.replace("return 7", "return 9"),
            twice.clone(),
            twice.replace("size :: 20;", "size :: 21;"),
            without(&twice, "size :: 10;"),
            twice.clone(),
        ],
    );
}

#[test]
fn an_overload_is_added_and_removed_in_place() {
    let main = with(
        MAIN,
        "main ::",
        "shown :: () {\n    print(\"%\\n\", first);\n}",
    );
    let overload = with(
        &main,
        "main ::",
        "other :: (a: s64) -> s64 {\n    return a;\n}",
    );

    in_place(
        "duplicate-overload",
        &main,
        &[
            overload.clone(),
            overload.replace("other());", "other(3));"),
            overload,
            main.clone(),
        ],
    );
}

// A full check of two procedures that cannot be told apart records less of what follows than
// an edit in place would keep, used or not.
#[test]
fn a_procedure_that_repeats_an_overload_is_checked_with_the_program() {
    let main = "#import \"Basic\";\n\
        demo :: () {\n    Node :: struct {\n        value: int;\n    }\n    n := New(Node);\n    \
        x := other;\n    print(\"%\\n\", n.value);\n}\n\
        other :: () -> s64 {\n    return 7;\n}\n\
        main :: () {\n    demo();\n}\n";
    let copy = "other :: () -> s64 {\n    return 9;\n}";

    checked_again(
        "duplicate-clash-used",
        main,
        &with(main, "main ::", copy),
        DeclarationFallback::Duplicate,
    );
    checked_again(
        "duplicate-clash-unused",
        MAIN,
        &with(MAIN, "main ::", "spare :: () {\n}\nspare :: () {\n}"),
        DeclarationFallback::Duplicate,
    );
}

#[test]
fn a_procedure_and_a_constant_of_one_name_are_edited_in_place() {
    let constant = with(MAIN, "main ::", "other :: 3;");

    in_place(
        "duplicate-kinds",
        MAIN,
        &[
            constant.clone(),
            without(&constant, "other :: () -> s64 {\n    return 7;\n}"),
            constant,
            MAIN.to_owned(),
        ],
    );
}

#[test]
fn a_name_taken_twice_by_more_than_single_declarations_checks_the_program_again() {
    checked_again(
        "duplicate-list",
        MAIN,
        &with(MAIN, "main ::", "size, second :: 1, 2;"),
        DeclarationFallback::Duplicate,
    );
}
