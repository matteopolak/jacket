//! What the actions on an expansion write in its place.
use test_support::lsp::server::{Setup, applied};

/// `program` after the action `title` offered at `cursor`.
fn after_action(program: &str, cursor: &str, title: &str) -> Option<String> {
    let (mut server, main) = Setup::stdlib().open(program);
    let actions = server.code_actions(&main, cursor);
    let action = actions.into_iter().find(|a| a.title == title)?;
    let edits = action
        .edits
        .values()
        .next()
        .expect("the action has an edit");

    Some(applied(program, edits))
}

#[test]
fn a_run_result_is_written_so_that_it_keeps_its_type() {
    let program = "E :: enum { A; B; }\nmain :: () {\n    a := #run -> int { return 3; };\n    b := #run -> u8 { return 3; };\n    c := #run -> float64 { return 2; };\n    d := #run -> float32 { return 2; };\n    e := #run E.B;\n}\n";

    for (cursor, line) in [
        ("a := #|run", "a := 3;"),
        ("b := #|run", "b := cast(u8) 3;"),
        ("c := #|run", "c := cast(float64) 2.0;"),
        ("d := #|run", "d := 2.0;"),
    ] {
        let out = after_action(program, cursor, "Replace #run with its value");

        assert!(
            out.as_deref().is_some_and(|o| o.contains(line)),
            "{cursor}: expected {line:?}\n{program}\nactual: {out:?}"
        );
    }

    assert_eq!(
        after_action(program, "e := #|run", "Replace #run with its value"),
        None,
        "{program}"
    );
}

#[test]
fn inlined_statements_stay_statements_after_a_condition() {
    let program = "main :: () {\n    n := 0;\n    if n == 0 #insert \"n += 1; n += 2;\";\n}\n";

    let out = after_action(program, "#|insert", "Inline #insert").unwrap();

    assert!(out.contains("if n == 0 { n += 1; n += 2; }\n"), "{out}");
}
