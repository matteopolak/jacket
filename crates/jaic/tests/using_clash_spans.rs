//! A name brought in twice through `using` is reported at the second declaration of the name,
//! with notes at the other declaration and at each `using` that brought a name in.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::diagnostics::Diagnostic;
use jaic::source::Span;
use test_support::compiler::compile_source;

fn failure(source: &str) -> Diagnostic {
    match compile_source(source).1 {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => *error,
    }
}

/// The offset of the first occurrence of `needle` in `source`.
fn offset(source: &str, needle: &str) -> u32 {
    source.find(needle).expect(needle) as u32
}

/// Where the notes with `text` point.
fn note_at(error: &Diagnostic, text: &str) -> Vec<u32> {
    error
        .notes
        .iter()
        .filter(|(span, note)| *span != Span::NONE && note == text)
        .map(|(span, _)| span.start)
        .collect()
}

#[test]
fn struct_clash_points_at_the_second_field_with_notes_on_both_usings() {
    let source = "A :: struct { x: int; }\nB :: struct { x: float; }\n\
                  C :: struct { using a: A; using b: B; }\nmain :: () {}";
    let error = failure(source);

    assert_eq!(error.message, "the name `x` is brought in twice");
    assert_eq!(error.span.start, offset(source, "x: float"));
    assert_eq!(
        note_at(&error, "`x` is also declared here"),
        [offset(source, "x: int")]
    );
    assert_eq!(
        note_at(&error, "`x` comes into scope through this `using`"),
        [offset(source, "a: A"), offset(source, "b: B")]
    );
}

#[test]
fn a_clash_through_a_nested_using_points_at_the_inner_field() {
    let source = "A :: struct { x: int; }\nInner :: struct { x: float; }\n\
                  B :: struct { using i: Inner; }\n\
                  C :: struct { using a: A; using b: B; }\nmain :: () {}";
    let error = failure(source);

    assert_eq!(error.span.start, offset(source, "x: float"));
    assert_eq!(
        note_at(&error, "`x` is also declared here"),
        [offset(source, "x: int")]
    );
}

#[test]
fn a_declaration_after_a_used_variable_clashes_with_the_member() {
    let source = "Outer :: struct { x: s32; }\nmain :: () { o: Outer; using o; x := 1; }";
    let error = failure(source);

    assert_eq!(error.span.start, offset(source, "x := 1"));
    assert_eq!(
        note_at(&error, "`x` is also declared here"),
        [offset(source, "x: s32")]
    );
    assert_eq!(
        note_at(&error, "`x` comes into scope through this `using`"),
        [offset(source, "o; x")]
    );
}

#[test]
fn a_using_after_a_constant_clashes_at_the_member() {
    let source = "Outer :: struct { x: s32; }\nmain :: () { o: Outer; x :: 5; using o; }";
    let error = failure(source);

    assert_eq!(error.span.start, offset(source, "x: s32"));
    assert_eq!(
        note_at(&error, "`x` is also declared here"),
        [offset(source, "x :: 5")]
    );
    assert_eq!(
        note_at(&error, "`x` comes into scope through this `using`"),
        [offset(source, "o; }")]
    );
}
