//! A note that points at a declaration marks its name, and the note on a compile-time run marks
//! the `#run`, so a long header is not underlined from end to end.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::Diagnostic;
use jaic::sema::Compiler;
use test_support::compiler::{compile_virtual, compile_with_stdlib};

/// The text each note of `error` marks, with the note.
fn marks(compiler: &Compiler, error: &Diagnostic) -> Vec<(String, String)> {
    error
        .notes
        .iter()
        .filter(|(span, _)| span.end > span.start)
        .map(|(span, note)| {
            (
                compiler.src.sources.snippet(*span).to_string(),
                note.clone(),
            )
        })
        .collect()
}

#[test]
fn a_run_that_fails_is_marked_at_its_directive() {
    let (compiler, result) = compile_with_stdlib(
        "#import \"Basic\";
check :: (x: s64) -> Type { assert(x == 0, \"two columns\"); return s64; }
query :: (first: s64, second: string) -> #run check(1), bool #expand { return true, false; }
main :: () { rows, error := query(1, \"select\"); }",
    );
    let Err(error) = result else {
        panic!("expected the `#run` in the return type to fail");
    };
    let notes = marks(&compiler, &error);
    let marked = |note: &str| {
        notes
            .iter()
            .find(|(_, n)| n.contains(note))
            .map(|(marked, _)| marked.as_str())
    };

    assert_eq!(
        marked("compile-time code started here"),
        Some("#run"),
        "{notes:?}"
    );
}

#[test]
fn a_near_miss_marks_the_name_of_the_overload() {
    let (compiler, result) = compile_virtual(
        &[(
            "/main.jai",
            "f :: inline (x: s32) {}
f :: (x: string) {}
main :: () { a: s64 = 1; f(a); }",
        )],
        "/main.jai",
        |_| {},
    );
    let Err(error) = result else {
        panic!("expected no overload to take an s64");
    };
    let notes = marks(&compiler, &error);
    let marked: Vec<&str> = notes.iter().map(|(m, _)| m.as_str()).collect();

    assert_eq!(marked, ["f"], "{notes:?}");
}

#[test]
fn a_call_that_does_not_fit_marks_the_name_it_was_declared_under() {
    let (compiler, result) = compile_virtual(
        &[(
            "/main.jai",
            "query :: (first: s64, second: string) -> bool #expand { return true; }
main :: () { found := query(1, 2); }",
        )],
        "/main.jai",
        |_| {},
    );
    let Err(error) = result else {
        panic!("expected the second argument to be refused");
    };
    let notes = marks(&compiler, &error);

    assert!(
        notes.contains(&("query".to_string(), "`query` is declared here".to_string())),
        "{notes:?}"
    );
}
