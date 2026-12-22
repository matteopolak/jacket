//! What the actions on an expansion write in its place.
use jai_language_server::{Position, Range};
use test_support::lsp::{at_nth, session, uri};

/// `program` after the action `title` offered at the `n`th `needle`.
fn after_action(program: &str, needle: &str, n: usize, title: &str) -> Option<String> {
    let mut s = session();

    s.open(uri(), 1, program.into()).unwrap();
    let cursor = at_nth(program, needle, n, 1);
    let range = Range {
        start: cursor,
        end: cursor,
    };
    let actions = s.code_actions(&uri(), range).unwrap();
    let action = actions.into_iter().find(|a| a.title == title)?;
    let byte = |p: Position| {
        let before: usize = program
            .split_inclusive('\n')
            .take(p.line as usize)
            .map(str::len)
            .sum();

        // The programs are ASCII.
        before + p.character as usize
    };
    let mut out = program.to_string();

    for edit in action.edit.unwrap().1.iter().rev() {
        out.replace_range(byte(edit.range.start)..byte(edit.range.end), &edit.new_text);
    }

    Some(out)
}

#[test]
fn a_run_result_is_written_so_that_it_keeps_its_type() {
    let program = "E :: enum { A; B; }\nmain :: () {\n    a := #run -> int { return 3; };\n    b := #run -> u8 { return 3; };\n    c := #run -> float64 { return 2; };\n    d := #run -> float32 { return 2; };\n    e := #run E.B;\n}\n";
    let becomes = |n, line: &str| {
        let out = after_action(program, "#run", n, "Replace #run with its value");

        assert!(out.as_deref().is_some_and(|o| o.contains(line)), "{out:?}");
    };

    becomes(0, "a := 3;");
    becomes(1, "b := cast(u8) 3;");
    becomes(2, "c := cast(float64) 2.0;");
    becomes(3, "d := 2.0;");
    assert_eq!(
        after_action(program, "#run", 4, "Replace #run with its value"),
        None
    );
}

#[test]
fn inlined_statements_stay_statements_after_a_condition() {
    let program = "main :: () {\n    n := 0;\n    if n == 0 #insert \"n += 1; n += 2;\";\n}\n";

    let out = after_action(program, "#insert", 0, "Inline #insert").unwrap();

    assert!(out.contains("if n == 0 { n += 1; n += 2; }\n"), "{out}");
}
