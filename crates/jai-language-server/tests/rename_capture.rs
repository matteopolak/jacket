//! Renames that would change what another name refers to, or miss a use, are refused.
use jai_language_server::DocumentUri;
use serde_json::{Value, json};
use test_support::lsp::server::{Doc, Server, Setup, applied};

/// Why renaming the name at `cursor` to `to` is refused.
#[track_caller]
fn refused(program: &str, cursor: &str, to: &str) -> String {
    let (mut server, main) = Setup::stdlib().open(program);

    refusal(&mut server, &main, cursor, to)
}

#[track_caller]
fn refusal(server: &mut Server, doc: &Doc, cursor: &str, to: &str) -> String {
    match try_rename(server, doc, cursor, to) {
        Err(why) => why,
        Ok(answer) => panic!(
            "renaming at {cursor:?} to `{to}` is not refused: {answer}\n{}",
            doc.text()
        ),
    }
}

/// The answer to the rename, or why the server refused it. A panic in the server fails the test.
#[track_caller]
fn try_rename(server: &mut Server, doc: &Doc, cursor: &str, to: &str) -> Result<Value, String> {
    server.try_query("textDocument/rename", doc, cursor, json!({ "newName": to }))
}

/// `program` after renaming the name at `cursor` to `to`.
#[track_caller]
fn renamed(program: &str, cursor: &str, to: &str) -> String {
    let (mut server, main) = Setup::stdlib().open(program);
    let mut changes = server.rename(&main, cursor, to);
    let edits = changes.remove(main.uri()).expect("edits of main.jai");

    assert!(changes.is_empty(), "{changes:?}");
    applied(program, &edits)
}

/// The refusal of renaming `old` to `new` because that would capture the `new` used at `used`.
fn captures(old: &str, new: &str, used: u32, declared: u32) -> String {
    format!(
        "renaming `{old}` to `{new}` would capture the `{new}` used at /lsp-test/main.jai:{used} (declared at /lsp-test/main.jai:{declared})"
    )
}

/// The refusal of renaming `old` to `new` because a use of `old` would then mean another `new`.
fn hides(old: &str, new: &str, used: u32, declared: u32) -> String {
    format!(
        "renaming `{old}` to `{new}` makes the use at /lsp-test/main.jai:{used} refer to the `{new}` declared at /lsp-test/main.jai:{declared}"
    )
}

/// The refusal of renaming `old` to `new` because `new` is declared at `line` of the same scope.
fn twice(old: &str, new: &str, line: u32) -> String {
    format!(
        "renaming `{old}` to `{new}` declares it twice: it is already declared at /lsp-test/main.jai:{line}"
    )
}

/// The refusal of renaming `old`, which the string `#insert`ed at `line` also writes.
fn inserted(old: &str, line: u32) -> String {
    format!(
        "`{old}` is also written in the code of an `#insert`ed or added string at /lsp-test/main.jai:{line}, which a rename cannot edit"
    )
}

const PRELUDE: &str = "#import \"Basic\";\n\n";

#[test]
fn a_local_may_not_take_the_name_of_a_global_used_in_its_scope() {
    let program = format!(
        "{PRELUDE}total := 100;\n\nmain :: () {{\n    count := 1;\n    print(\"% %\\n\", count, total);\n}}\n"
    );

    assert_eq!(
        refused(&program, "count := 1", "total"),
        captures("count", "total", 7, 3)
    );
}

#[test]
fn a_global_may_not_take_the_name_of_a_local_around_one_of_its_uses() {
    let program = format!(
        "{PRELUDE}count := 100;\n\nmain :: () {{\n    total := 1;\n    print(\"% %\\n\", count, total);\n}}\n"
    );

    assert_eq!(
        refused(&program, "count := 100", "total"),
        hides("count", "total", 7, 6)
    );
}

#[test]
fn a_local_may_not_take_the_name_of_an_outer_local_used_in_its_scope() {
    let program = format!(
        "{PRELUDE}main :: () {{\n    total := 100;\n    {{\n        count := 1;\n        print(\"% %\\n\", count, total);\n    }}\n}}\n"
    );

    assert_eq!(
        refused(&program, "count := 1", "total"),
        captures("count", "total", 7, 4)
    );
    assert_eq!(
        refused(&program, "total := 100", "count"),
        hides("total", "count", 7, 6)
    );
}

#[test]
fn a_name_may_not_be_declared_twice_in_one_scope() {
    let program = "main :: () {\n    count := 1;\n    total := 2;\n}\n";

    assert_eq!(
        refused(program, "count := 1", "total"),
        twice("count", "total", 3)
    );
    assert_eq!(
        refused(program, "total := 2", "count"),
        twice("total", "count", 2)
    );
}

#[test]
fn a_loop_may_not_capture_a_local_as_it() {
    let program = "main :: () {\n    sum := 0;\n    for 0..3 {\n        sum += 1;\n    }\n}\n";

    assert_eq!(refused(program, "sum := 0", "it"), hides("sum", "it", 4, 3));
}

#[test]
fn a_local_may_shadow_a_name_its_scope_does_not_use() {
    let program = format!(
        "{PRELUDE}total := 100;\n\nshow :: () {{\n    print(\"%\\n\", total);\n}}\n\nmain :: () {{\n    count := 1;\n    print(\"%\\n\", count);\n}}\n"
    );

    assert_eq!(
        renamed(&program, "count := 1", "total"),
        program.replace("count", "total")
    );
}

#[test]
fn a_name_another_procedure_declares_is_free() {
    let program = "one :: () {\n    total := 1;\n    total += 1;\n}\n\nmain :: () {\n    count := 1;\n    count += 1;\n}\n";

    assert_eq!(
        renamed(program, "count := 1", "total"),
        program.replace("count", "total")
    );
}

#[test]
fn a_name_used_inside_an_insert_string_is_not_renamed() {
    let program = format!(
        "{PRELUDE}main :: () {{\n    count := 1;\n    #insert \"count += 1;\";\n    print(\"%\\n\", count);\n}}\n"
    );

    assert_eq!(
        refused(&program, "count := 1", "total"),
        inserted("count", 5)
    );
}

#[test]
fn a_global_used_only_inside_an_insert_string_is_not_renamed() {
    let program = "count := 0;\n\nmain :: () {\n    #insert \"count += 1;\";\n}\n";

    assert_eq!(
        refused(program, "count := 0", "total"),
        inserted("count", 4)
    );
}

#[test]
fn a_declaration_written_by_an_insert_string_is_not_renamed() {
    let program = "main :: () {\n    #insert \"count := 1;\";\n    count += 1;\n}\n";

    let (mut server, main) = Setup::stdlib().open(program);
    let answer = try_rename(&mut server, &main, "count +=", "total");

    // The declaration is in the string, so there is nothing to rename.
    assert_eq!(answer, Ok(Value::Null), "{program}");
}

#[test]
fn a_built_insert_string_that_names_it_is_not_renamed() {
    let program = "main :: () {\n    count := 1;\n    CODE :: #run tprint(\"% += 1;\", \"count\");\n    #insert CODE;\n}\n\n#import \"Basic\";\n";

    assert_eq!(
        refused(program, "count := 1", "total"),
        inserted("count", 4)
    );
}

#[test]
fn a_field_may_not_take_the_name_of_another_field() {
    let program = "S :: struct {\n    a: int;\n    b: int;\n}\n\nmain :: () {\n    s: S;\n    s.a = s.b;\n}\n";

    assert_eq!(refused(program, "a: int", "b"), twice("a", "b", 3));
}

#[test]
fn a_field_brought_in_by_using_may_not_capture_a_global() {
    let program = "total := 100;\n\nS :: struct {\n    a: int;\n}\n\nmain :: () {\n    s: S;\n    using s;\n    a = total;\n}\n";

    assert_eq!(
        refused(program, "a: int", "total"),
        captures("a", "total", 10, 1)
    );
}

#[test]
fn a_field_takes_a_name_only_unrelated_code_uses() {
    let program = "total := 100;\n\nS :: struct {\n    a: int;\n}\n\nmain :: () {\n    s: S;\n    s.a = total;\n}\n";

    assert_eq!(
        renamed(program, "a: int", "total"),
        program
            .replace("a: int", "total: int")
            .replace("s.a", "s.total")
    );
}

#[test]
fn a_global_used_in_another_file_is_checked_there() {
    let mut server = Setup::stdlib()
        .project(&[
            (
                "main.jai",
                "#load \"other.jai\";\n\ncount := 1;\n\nmain :: () {\n    show();\n}\n",
            ),
            (
                "other.jai",
                "show :: () {\n    total := 2;\n    total += count;\n}\n",
            ),
        ])
        .start();
    let main = server.open_disk("main.jai");
    let other = DocumentUri::parse(&server.uri("other.jai")).unwrap();
    let other = other.path();

    assert_eq!(
        refusal(&mut server, &main, "count := 1", "total"),
        format!(
            "renaming `count` to `total` makes the use at {other}:3 refer to the `total` declared at {other}:2"
        )
    );
}

#[test]
fn a_lambda_parameter_may_not_capture_a_local() {
    let program = "apply :: (f: (int) -> int) -> int {\n    return f(1);\n}\n\nmain :: () {\n    n := apply(x => {\n        count := 2;\n        return x + count;\n    });\n}\n";

    assert_eq!(
        refused(program, "count := 2", "x"),
        captures("count", "x", 8, 6)
    );
}

#[test]
fn a_literal_field_name_is_not_taken_for_a_use_in_a_scope() {
    let program = "S :: struct {\n    a: int;\n}\n\nmain :: () {\n    total := 1;\n    s := S.{a = total};\n}\n";

    assert_eq!(
        renamed(program, "a: int", "total"),
        program
            .replace("a: int", "total: int")
            .replace("{a = total}", "{total = total}")
    );
}
