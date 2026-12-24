//! An error in the body of a polymorphic instance carries a note at the call that made the
//! instance, naming what its polymorphic variables were bound to. See docs/spec/polymorphism/polymorphism.md.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::Diagnostic;
use jaic::source::Span;
use test_support::compiler::compile_source;

fn failure(source: &str) -> Diagnostic {
    match compile_source(source).1 {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => *error,
    }
}

fn text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

fn instantiation_notes<'a>(source: &'a str, error: &'a Diagnostic) -> Vec<(&'a str, &'a str)> {
    error
        .notes
        .iter()
        .filter(|(span, note)| *span != Span::NONE && note.contains("instantiated"))
        .map(|(span, note)| (text(source, *span), note.as_str()))
        .collect()
}

#[test]
fn a_body_error_notes_the_call_that_bound_the_variable() {
    let source = "find :: (table: [] $T, name: string) { for table if it.name == name return; }\n\
                  main :: () { find(int.[1, 2], \"a\"); }";
    let error = failure(source);

    assert_eq!(text(source, error.span), "name", "{}", error.message);
    assert_eq!(
        instantiation_notes(source, &error),
        [(
            "find(int.[1, 2], \"a\")",
            "`find` is instantiated here with `T = s64`"
        )]
    );
}

#[test]
fn a_body_that_fits_has_no_note() {
    let source = "S :: struct { name: string; }\n\
                  find :: (table: [] $T, name: string) { for table if it.name == name return; }\n\
                  main :: () { find(S.[], \"a\"); }";
    let (_, result) = compile_source(source);

    if let Err(error) = result {
        panic!("{}", error.message);
    }
}
