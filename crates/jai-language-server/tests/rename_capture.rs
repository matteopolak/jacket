//! Renames that would change what another name refers to, or miss a use, are refused.
use test_support::lsp::{at_nth, open, open_file, project, uri};

/// Why renaming the name at occurrence `n` of `needle` to `to` is refused.
fn refused(program: &str, needle: &str, n: usize, to: &str) -> String {
    let s = open(program);

    s.rename(&uri(), at_nth(program, needle, n, 0), to)
        .expect_err("the rename is refused")
        .to_string()
}

/// How many places renaming the name at occurrence `n` of `needle` to `to` edits.
fn edits(program: &str, needle: &str, n: usize, to: &str) -> usize {
    let s = open(program);
    let edits = s
        .rename(&uri(), at_nth(program, needle, n, 0), to)
        .unwrap()
        .expect("rename");

    edits.iter().map(|(_, list)| list.len()).sum()
}

const PRELUDE: &str = "#import \"Basic\";\n\n";

#[test]
fn a_local_may_not_take_the_name_of_a_global_used_in_its_scope() {
    let program = format!(
        "{PRELUDE}total := 100;\n\nmain :: () {{\n    count := 1;\n    print(\"% %\\n\", count, total);\n}}\n"
    );
    let why = refused(&program, "count", 0, "total");

    assert!(
        why.contains("`total`") && why.contains("main.jai:3"),
        "{why}"
    );
}

#[test]
fn a_global_may_not_take_the_name_of_a_local_around_one_of_its_uses() {
    let program = format!(
        "{PRELUDE}count := 100;\n\nmain :: () {{\n    total := 1;\n    print(\"% %\\n\", count, total);\n}}\n"
    );
    let why = refused(&program, "count", 0, "total");

    assert!(
        why.contains("`total`") && why.contains("main.jai:6"),
        "{why}"
    );
}

#[test]
fn a_local_may_not_take_the_name_of_an_outer_local_used_in_its_scope() {
    let program = format!(
        "{PRELUDE}main :: () {{\n    total := 100;\n    {{\n        count := 1;\n        print(\"% %\\n\", count, total);\n    }}\n}}\n"
    );

    refused(&program, "count", 0, "total");
    refused(&program, "total", 0, "count");
}

#[test]
fn a_name_may_not_be_declared_twice_in_one_scope() {
    let program = "main :: () {\n    count := 1;\n    total := 2;\n}\n";

    refused(program, "count", 0, "total");
    refused(program, "total", 0, "count");
}

#[test]
fn a_loop_may_not_capture_a_local_as_it() {
    let program = "main :: () {\n    sum := 0;\n    for 0..3 {\n        sum += 1;\n    }\n}\n";

    refused(program, "sum", 0, "it");
}

#[test]
fn a_local_may_shadow_a_name_its_scope_does_not_use() {
    let program = format!(
        "{PRELUDE}total := 100;\n\nshow :: () {{\n    print(\"%\\n\", total);\n}}\n\nmain :: () {{\n    count := 1;\n    print(\"%\\n\", count);\n}}\n"
    );

    assert_eq!(edits(&program, "count", 0, "total"), 2);
}

#[test]
fn a_name_another_procedure_declares_is_free() {
    let program = "one :: () {\n    total := 1;\n    total += 1;\n}\n\nmain :: () {\n    count := 1;\n    count += 1;\n}\n";

    assert_eq!(edits(program, "count", 0, "total"), 2);
}

#[test]
fn a_name_used_inside_an_insert_string_is_not_renamed() {
    let program = format!(
        "{PRELUDE}main :: () {{\n    count := 1;\n    #insert \"count += 1;\";\n    print(\"%\\n\", count);\n}}\n"
    );
    let why = refused(&program, "count", 0, "total");

    assert!(why.contains("#insert"), "{why}");
}

#[test]
fn a_global_used_only_inside_an_insert_string_is_not_renamed() {
    let program = "count := 0;\n\nmain :: () {\n    #insert \"count += 1;\";\n}\n";

    refused(program, "count", 0, "total");
}

#[test]
fn a_declaration_written_by_an_insert_string_is_not_renamed() {
    let program = "main :: () {\n    #insert \"count := 1;\";\n    count += 1;\n}\n";

    let s = open(program);
    let at = at_nth(program, "count +=", 0, 0);

    assert!(matches!(s.rename(&uri(), at, "total"), Ok(None) | Err(_)));
}

#[test]
fn a_built_insert_string_that_names_it_is_not_renamed() {
    let program = "main :: () {\n    count := 1;\n    CODE :: #run tprint(\"% += 1;\", \"count\");\n    #insert CODE;\n}\n\n#import \"Basic\";\n";

    refused(program, "count", 0, "total");
}

#[test]
fn a_field_may_not_take_the_name_of_another_field() {
    let program = "S :: struct {\n    a: int;\n    b: int;\n}\n\nmain :: () {\n    s: S;\n    s.a = s.b;\n}\n";

    refused(program, "a: int", 0, "b");
}

#[test]
fn a_field_brought_in_by_using_may_not_capture_a_global() {
    let program = "total := 100;\n\nS :: struct {\n    a: int;\n}\n\nmain :: () {\n    s: S;\n    using s;\n    a = total;\n}\n";

    refused(program, "a: int", 0, "total");
}

#[test]
fn a_field_takes_a_name_only_unrelated_code_uses() {
    let program = "total := 100;\n\nS :: struct {\n    a: int;\n}\n\nmain :: () {\n    s: S;\n    s.a = total;\n}\n";

    assert_eq!(edits(program, "a: int", 0, "total"), 2);
}

#[test]
fn a_global_used_in_another_file_is_checked_there() {
    let directory = project(
        "rename-capture",
        &[
            (
                "main.jai",
                "#load \"other.jai\";\n\ncount := 1;\n\nmain :: () {\n    show();\n}\n",
            ),
            (
                "other.jai",
                "show :: () {\n    total := 2;\n    total += count;\n}\n",
            ),
        ],
    );
    let (s, main, text) = open_file(directory.path(), "main.jai");
    let why = s
        .rename(&main, at_nth(&text, "count", 0, 0), "total")
        .expect_err("the rename is refused")
        .to_string();

    assert!(why.contains("other.jai"), "{why}");
}

#[test]
fn a_lambda_parameter_may_not_capture_a_local() {
    let program = "apply :: (f: (int) -> int) -> int {\n    return f(1);\n}\n\nmain :: () {\n    n := apply(x => {\n        count := 2;\n        return x + count;\n    });\n}\n";

    refused(program, "count", 0, "x");
}

#[test]
fn a_literal_field_name_is_not_taken_for_a_use_in_a_scope() {
    let program = "S :: struct {\n    a: int;\n}\n\nmain :: () {\n    total := 1;\n    s := S.{a = total};\n}\n";

    assert_eq!(edits(program, "a: int", 0, "total"), 2);
}
