//! A polymorphic struct that an edit takes the last use of away, or gives the first one, answers
//! as one that never had it, or always did.
use jai_language_server::DeclarationFallback;

use crate::in_place::{checked_again, compiled_again, in_place};

const MAIN: &str = "#import \"Basic\";\n\
    Node :: struct(T: Type) {\n    next: *Node(T);\n    value: T;\n}\n\
    other :: () -> s64 {\n    return 7;\n}\n\
    main :: () {\n    print(\"%\\n\", other());\n}\n";

fn declared() -> String {
    MAIN.replace("main ::", "held: Node(int);\nmain ::")
}

fn in_body() -> String {
    MAIN.replace("main :: () {\n", "main :: () {\n    node: Node(int);\n")
}

/// The edit from `from` to `to` answers as a session opened on `to`.
fn checked(name: &str, from: &str, to: &str) {
    checked_again(name, from, to, DeclarationFallback::Instances);
}

#[test]
fn the_first_use_of_a_generic_struct_in_a_declaration() {
    checked("instance-declared", MAIN, &declared());
}

#[test]
fn the_last_use_of_a_generic_struct_in_a_declaration() {
    checked("instance-undeclared", &declared(), MAIN);
}

#[test]
fn another_instance_of_a_generic_struct() {
    let two = declared().replace("main ::", "more: Node(float);\nmain ::");

    checked("instance-second", &declared(), &two);
    checked("instance-first-of-two", &two, &declared());
}

#[test]
fn a_body_edit_that_adds_or_removes_the_use_of_a_generic_struct() {
    for (name, from, to) in [
        ("instance-in-body", MAIN.to_owned(), in_body()),
        ("instance-out-of-body", in_body(), MAIN.to_owned()),
    ] {
        compiled_again(name, &from, &to);
    }
}

#[test]
fn an_edit_that_keeps_the_instances_is_made_in_place() {
    let used = declared();
    let size = used.replace("main ::", "size :: 4;\nmain ::");

    in_place(
        "instance-kept",
        &used,
        &[size, used.replace("return 7", "return 9"), used.clone()],
    );
}
