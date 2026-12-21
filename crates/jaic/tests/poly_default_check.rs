//! A default of a polymorphic parameter is checked once for every instantiation, whether or not
//! the call passes that parameter. See docs/spec/procedures/procedures.md.
use jaic::diagnostics::Diagnostic;
use jaic::source::Span;
use test_support::compiler::compile_source;

const PROC: &str = "f :: (x: $T, y: T = 5) { }\n";

fn failure(source: &str) -> Diagnostic {
    match compile_source(source).1 {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => *error,
    }
}

fn text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

#[test]
fn a_default_that_does_not_fit_the_instance_is_an_error_even_when_passed() {
    for call in [r#"f("a", "b");"#, r#"f("a");"#] {
        let source = format!("{PROC}main :: () {{ {call} }}");
        let error = failure(&source);

        assert_eq!(text(&source, error.span), "5", "{call}: {}", error.message);
        let notes: Vec<_> = error
            .notes
            .iter()
            .filter(|(span, note)| *span != Span::NONE && note.contains("instantiated"))
            .map(|(span, note)| (text(&source, *span), note.as_str()))
            .collect();

        assert_eq!(
            notes,
            [(
                call.trim_end_matches(';'),
                "`f` is instantiated here with `T = string`"
            )],
            "{call}"
        );
    }
}

#[test]
fn a_default_that_fits_every_instance_changes_nothing() {
    for call in [
        "f(1, 2);",
        "f(1);",
        "f(1.5, 2);",
        "f(1.5);",
        "f(cast(u8) 1, 2);",
    ] {
        let source = format!("{PROC}main :: () {{ {call} }}");
        let (_, result) = compile_source(&source);

        if let Err(error) = result {
            panic!("{call}: {}", error.message);
        }
    }
}

#[test]
fn a_default_naming_the_bound_type_is_checked_against_it() {
    let source = "f :: (x: $T, y: T = T.{}) { }\nmain :: () { f(1); f(\"a\", \"b\"); }";
    let (_, result) = compile_source(source);

    if let Err(error) = result {
        panic!("{}", error.message);
    }
}
