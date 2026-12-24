//! Notes and help on calls whose polymorphic parameters cannot be inferred: where `$T` is
//! declared, which argument failed to bind it or bound it differently, and how to give the type
//! by name. See `crates/jaic/src/ide/polymorphs.rs`.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::{Code, Diagnostic};
use jaic::source::Span;
use test_support::compiler::compile_source;

/// Compile `source`, which must fail, and return its source text and the error.
fn failure(source: &str) -> (String, Box<Diagnostic>) {
    let (_, result) = compile_source(source);

    match result {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => (source.to_string(), error),
    }
}

/// The source text a located note points at, paired with the note.
fn located(source: &str, d: &Diagnostic) -> Vec<(String, String)> {
    d.notes
        .iter()
        .filter(|(span, _)| *span != Span::NONE)
        .map(|(span, note)| {
            (
                source[span.start as usize..span.end as usize].to_string(),
                note.clone(),
            )
        })
        .collect()
}

#[test]
fn unbound_variable_points_at_its_declaration() {
    let (source, error) = failure("none :: (n: int, rest: ..$T) {}\nmain :: () { none(1); }");

    assert!(
        error
            .message
            .contains("could not infer polymorphic type `$T`")
    );
    let notes = located(&source, &error);

    assert!(
        notes.iter().any(|(at, note)| at == "$T"
            && note.contains("`$T` is declared here, in the type of `rest`")),
        "{notes:?}"
    );
    // No argument was passed for `rest`, so none is blamed.
    assert!(
        !notes.iter().any(|(_, n)| n.contains("argument")),
        "{notes:?}"
    );
    assert!(
        error.help.iter().any(|h| h.contains("`T = s64`")),
        "{:?}",
        error.help
    );
}

#[test]
fn unbound_variable_names_the_argument_that_gave_nothing() {
    let (source, error) =
        failure("k :: (xs: [$N] $T) -> int { return N; }\nmain :: () { k(.[1, 2, 3]); }");
    let notes = located(&source, &error);

    assert!(
        notes
            .iter()
            .any(|(at, note)| at == ".[1, 2, 3]"
                && note.contains("gave nothing for `$T` in `[$N] $T`")),
        "{notes:?}"
    );
}

#[test]
fn naming_the_type_makes_the_suggested_call_compile() {
    let (_, result) = compile_source(
        "none :: (n: int, rest: ..$T) {}\nk :: (xs: [$N] $T) -> int { return N; }\n\
         main :: () { none(1, T = s64); k(.[1, 2, 3], T = s64); }",
    );

    assert!(result.is_ok());
}

#[test]
fn conflicting_arguments_each_get_a_note_with_their_type() {
    let (source, error) = failure(
        "Box :: struct($T: Type) { v: T; }\nboth :: (a: $T, b: Box($T)) {}\n\
         main :: () { s: Box(string); both(1, s); }",
    );

    assert!(error.message.contains("conflicting types for `$T`"));
    let notes = located(&source, &error);

    assert!(
        notes
            .iter()
            .any(|(at, n)| at == "1" && n.contains("comes from this argument, of type `s64`")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|(at, n)| at == "s"
            && n.contains("of type `Box(string)`, gives a different `$T`")),
        "{notes:?}"
    );
    assert!(
        error.help.iter().any(|h| h.contains("cast(")),
        "{:?}",
        error.help
    );
}

#[test]
fn casting_an_argument_resolves_a_conflict() {
    let (_, result) = compile_source(
        "f :: (a: $T, b: T) -> T { return a; }\n\
         main :: () { y: float = 1; z: s64 = 2; w := f(y, cast(float) z); }",
    );

    assert!(result.is_ok());
}

/// The source text `span` covers.
fn text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

#[test]
fn slice_pattern_mismatch_is_reported_at_the_argument() {
    let (source, error) = failure("v :: (a: [] $T) {}\nmain :: () { x: int = 3; v(x); }");

    assert_eq!(text(&source, error.span), "x", "{}", error.message);
    assert!(
        error.message.contains("expected an array, found s64"),
        "{}",
        error.message
    );
    assert!(
        located(&source, &error)
            .iter()
            .any(|(at, n)| at == "[] $T" && n.contains("the parameter's type is `[] $T`")),
        "{:?}",
        error.notes
    );
}

#[test]
fn array_pattern_mismatch_is_reported_at_the_argument() {
    let (source, error) = failure("r :: (a: [..] $T) {}\nmain :: () { arr: [3] int; r(arr); }");

    assert_eq!(text(&source, error.span), "arr", "{}", error.message);
    assert!(
        located(&source, &error)
            .iter()
            .any(|(_, n)| n.contains("the parameter's type is `[..] $T`")),
        "{:?}",
        error.notes
    );
}

#[test]
fn nested_pattern_mismatch_is_reported_at_the_argument() {
    let (source, error) = failure("p :: (a: [] *$T) {}\nmain :: () { xs: [2] int; p(xs); }");

    assert_eq!(text(&source, error.span), "xs", "{}", error.message);
    assert!(
        error.message.contains("expected a pointer, found s64"),
        "{}",
        error.message
    );
}

#[test]
fn a_literal_a_parameter_cannot_take_points_at_the_parameter_and_the_literal() {
    let (source, error) = failure("g :: (a: $T, count: int) {}\nmain :: () { g(1, .[1, 2]); }");

    assert!(
        error
            .message
            .contains("argument cannot be inferred as parameter type s64"),
        "{}",
        error.message
    );
    let notes = located(&source, &error);

    assert!(
        notes.iter().any(|(at, n)| at == "count: int"
            && n.contains("parameter `count` is declared here, with type `s64`")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|(at, n)| at == ".[1, 2]"
            && n.contains("a `.[...]` literal, which has no type of its own")),
        "{notes:?}"
    );
    assert!(
        error
            .help
            .iter()
            .any(|h| h.contains("a value of type `s64`")),
        "{:?}",
        error.help
    );
}

#[test]
fn an_inferred_member_and_a_struct_literal_are_described_too() {
    let (source, error) = failure("g :: (name: string) {}\nmain :: () { g(.{1, 2}); }");
    let notes = located(&source, &error);

    assert!(
        notes.iter().any(|(at, n)| at == ".{1, 2}"
            && n.contains("a `.{...}` literal, which has no type of its own")),
        "{notes:?}"
    );
    let (source, error) = failure("g :: (x: float) {}\nmain :: () { g(.A); }");
    let notes = located(&source, &error);

    assert!(
        notes
            .iter()
            .any(|(at, n)| at == ".A" && n.contains("an inferred member")),
        "{notes:?}"
    );
    assert!(
        error
            .help
            .iter()
            .any(|h| h.contains("`float32` is not an enum")),
        "{:?}",
        error.help
    );
}

#[test]
fn arrays_of_different_lengths_name_the_length_each_has() {
    let (source, error) = failure(
        "same :: (a: [$N] int, b: [N] int) {}\n\
         main :: () { x: [3] int; y: [4] int; same(x, y); }",
    );

    assert!(error.message.contains("does not match parameter type"));
    let notes = located(&source, &error);

    assert!(
        notes
            .iter()
            .any(|(at, n)| at == "x" && n.contains("has length 3, so `$N` is 3 (parameter `a`)")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|(at, n)| at == "y" && n.contains("has length 4, but `N` is 3")),
        "{notes:?}"
    );
    assert!(
        error
            .help
            .iter()
            .any(|h| h.contains("arrays of the same length")),
        "{:?}",
        error.help
    );
}

#[test]
fn arrays_of_the_same_length_compile() {
    let (_, result) = compile_source(
        "same :: (a: [$N] int, b: [N] int) {}\n\
         main :: () { x: [3] int; y: [3] int; same(x, y); }",
    );

    assert!(result.is_ok());
}

#[test]
fn an_element_type_mismatch_gets_no_length_notes() {
    let (_, error) = failure(
        "same :: (a: [$N] int, b: [N] int) {}\n\
         main :: () { x: [3] int; y: [3] string; same(x, y); }",
    );

    assert!(error.notes.iter().all(|(_, n)| !n.contains("has length")));
}

#[test]
fn overload_notes_say_why_a_short_literal_was_rejected() {
    let (_, error) = failure(
        "S :: struct { a: int; b: int; c: int; d: int; }\n\
         add :: (arr: *[..] $T, item: T) {}\n\
         add :: (arr: *[..] $T, items: ..T) {}\n\
         main :: () { arr: [..] S; add(*arr, .{1, 2, 3}); }",
    );

    assert_eq!(error.code, Code::CallNoOverloadMatchesArguments);
    let reasons = error
        .notes
        .iter()
        .filter(|(_, n)| {
            n.contains("not enough values in this struct literal (no value for member `d`)")
        })
        .count();

    assert_eq!(reasons, 2, "{:?}", error.notes);
}

/// The overload notes for `put(<literal>)` with `w` a `float64`, against two `float32` structs.
fn float64_member_notes(literal: &str) -> Vec<String> {
    let (_, error) = failure(&format!(
        "V2 :: struct {{ x: float32; y: float32; }}\n\
         V3 :: struct {{ x: float32; y: float32; z: float32; }}\n\
         put :: (p: V2) {{}}\n\
         put :: (p: V3) {{}}\n\
         main :: () {{ n: s32 = 8; w := cast(float64) n / 2; put({literal}); }}"
    ));

    assert_eq!(error.code, Code::CallNoOverloadMatchesArguments);
    error.notes.into_iter().map(|(_, n)| n).collect()
}

#[test]
fn overload_notes_name_the_types_of_a_member_value_that_does_not_convert() {
    for literal in [".{0, w}", ".{y = w}"] {
        let notes = float64_member_notes(literal);
        let reasons = notes
            .iter()
            .filter(|n| n.contains("the value for member `y` is `float64`, and `y` is `float32`"))
            .count();

        assert_eq!(reasons, 2, "{literal}: {notes:?}");
    }
}

#[test]
fn a_constant_that_does_not_fit_a_member_is_given_with_its_type() {
    let (_, error) = failure(
        "Options :: struct { width: s32; }\n\
         run :: (options: Options, app: *$T) {}\n\
         W :: 640.0;\n\
         main :: () { a: int; run(.{ width = W + 16 }, *a); }",
    );
    let text = error
        .notes
        .iter()
        .map(|(_, n)| n.as_str())
        .chain([error.message.as_str()])
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        text.contains("the value for member `width` is `float64`, and `width` is `s32`"),
        "{text}"
    );
    assert!(!text.contains("not a type it can build"), "{text}");
}

#[test]
fn a_literal_member_value_takes_the_member_type() {
    let (_, result) = compile_source(
        "V2 :: struct { x: float32; y: float32; }\n\
         V3 :: struct { x: float32; y: float32; z: float32; }\n\
         put :: (p: V2) {}\n\
         put :: (p: V3) {}\n\
         main :: () { k :: 1.0; x: float32 = 2; put(.{x, 0.5}); put(.{0.25, k, 0.5}); put(.{y = 0.5}); }",
    );

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn argument_failures_carry_their_kind_for_ranking() {
    use jaic::diagnostics::{ArgumentFault, Data};

    let (_, plain) = failure("f :: (a: int) {}\nmain :: () { f(\"x\"); }");

    assert_eq!(plain.data, Data::Argument(ArgumentFault::TypeMismatch));

    let (_, inferred) = failure("f :: (a: int) {}\nmain :: () { f(.[1, 2]); }");

    assert!(
        matches!(
            inferred.data,
            Data::Argument(ArgumentFault::CannotInfer | ArgumentFault::CannotInferBecause)
        ),
        "{:?}",
        inferred.data
    );
}

#[test]
fn a_conflict_names_its_variable_in_the_diagnostic_data() {
    use jaic::diagnostics::{ArgumentFault, Data};

    let (_, error) = failure(
        "Box :: struct($T: Type) { v: T; }\nboth :: (a: $T, b: Box($T)) {}\n\
         main :: () { s: Box(string); both(1, s); }",
    );

    assert!(
        matches!(error.data, Data::Argument(ArgumentFault::Conflict(name)) if name.as_str() == "T"),
        "{:?}",
        error.data
    );
}

#[test]
fn a_bool_mismatch_says_which_side_is_the_bool() {
    use jaic::diagnostics::{BoolRole, Data};

    let (_, given) = failure("main :: () { x: s64 = true; }");

    assert_eq!(given.data, Data::Bool(BoolRole::Given));

    let (_, wanted) = failure("main :: () { n: s64 = 1; b: bool = n; }");

    assert_eq!(wanted.data, Data::Bool(BoolRole::Wanted));

    let (_, iterated) = failure("main :: () { for true {} }");

    assert_eq!(iterated.data, Data::Bool(BoolRole::Given));
}
