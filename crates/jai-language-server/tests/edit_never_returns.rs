//! Which procedures never return is worked out from the whole program, so an edit works it out
//! again: the code after a call fades, or stops fading, as in a session opened on the text.
use crate::in_place::in_place;

const MAIN: &str = "#import \"Basic\";\n\
    exit :: (status: s32) #foreign;\n\
    stop :: () {\n    exit(1);\n}\n\
    other :: () -> s64 {\n    return 7;\n}\n\
    main :: () {\n    stop();\n    print(\"%\\n\", other());\n}\n";

#[test]
fn code_after_a_call_stops_fading_when_the_callee_returns_again() {
    let returns = MAIN.replace("    exit(1);\n", "    code := 1;\n");

    in_place(
        "never-returns-body",
        MAIN,
        &[returns.clone(), MAIN.to_owned(), returns],
    );
}

#[test]
fn a_replaced_declaration_changes_what_fades_after_a_call_to_it() {
    let returns = MAIN.replace(
        "stop :: () {\n    exit(1);",
        "stop :: (code: s32 = 1) {\n    print(\"%\\n\", code);",
    );

    in_place(
        "never-returns-declaration",
        MAIN,
        &[returns.clone(), MAIN.to_owned(), returns],
    );
}

#[test]
fn an_edit_of_the_caller_keeps_what_fades_after_the_call() {
    in_place(
        "never-returns-caller",
        MAIN,
        &[MAIN.replace("other());", "other() + 1);")],
    );
}
