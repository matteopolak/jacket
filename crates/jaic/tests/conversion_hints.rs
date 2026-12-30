//! The help on conversion and cast errors is a rewrite of the code: a `cast`, a dereference,
//! an address, a comparison, a range or a flag. Each test checks the message and the help, then
//! applies the edit to the source and compiles the result to show it type-checks.
//!
//! Ours: how jaic words, codes and hints its diagnostics

use jaic::diagnostics::Diagnostic;
use jaic::sema::Compiler;
use jaic::source::Applicability;
use test_support::compiler::compile_virtual;

const PRELUDE: &str = "P :: struct { x: s64; }
Q :: struct { y: s64; }
take :: (n: s32) -> s32 { return n; }
";

fn compile(source: &str) -> (Result<(), Box<Diagnostic>>, Compiler) {
    let (compiler, result) = compile_virtual(&[("/main.jai", source)], "/main.jai", |_| {});

    (result, compiler)
}

/// A program whose `main` is `body`, after the prelude.
fn program(body: &str) -> String {
    format!(
        "{PRELUDE}main :: () {{\n    a: s64 = 3;\n    b: float = 2;\n    u: u64 = 1;\n    k: bool = true;\n    {body}\n}}\n"
    )
}

fn error_of(source: &str) -> Diagnostic {
    match compile(source).0 {
        Err(d) => *d,
        Ok(()) => panic!("expected an error in:\n{source}"),
    }
}

/// The source with the replacements of suggestion `index` applied.
fn applied(source: &str, d: &Diagnostic, index: usize) -> String {
    let mut edits: Vec<_> = d.suggestions()[index]
        .replacements()
        .map(|(span, text)| (span.start as usize, span.end as usize, text.to_string()))
        .collect();

    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = source.to_string();

    for (start, end, text) in edits {
        out.replace_range(start..end, &text);
    }

    out
}

/// Fix `body`: the message begins with `message`, the first suggestion is titled `help`, and
/// applying it leaves `main` as `fixed` and a program that compiles.
#[track_caller]
fn fixes_to(body: &str, message: &str, help: &str, fixed: &str) {
    let source = program(body);
    let d = error_of(&source);

    assert!(d.message.starts_with(message), "{}", d.message);
    let suggestion = &d.suggestions()[0];

    assert_eq!(suggestion.title, help);
    assert_eq!(suggestion.applicability, Applicability::MaybeIncorrect);
    let result = applied(&source, &d, 0);

    assert_eq!(result, program(fixed));
    let (outcome, compiler) = compile(&result);

    if let Err(e) = outcome {
        panic!(
            "the fixed program does not compile:\n{}",
            e.render(&compiler.src.sources)
        );
    }
}

#[test]
fn an_assignment_between_integers_is_wrapped_in_a_cast() {
    fixes_to(
        "c: s32 = a;",
        "type mismatch: expected `s32`, found `s64`",
        "convert with `cast(s32)` if every value fits",
        "c: s32 = cast(s32) a;",
    );
}

#[test]
fn an_expression_is_parenthesised_inside_the_cast() {
    fixes_to(
        "c: s32 = a + 1;",
        "type mismatch: expected `s32`, found `s64`",
        "convert with `cast(s32)` if every value fits",
        "c: s32 = cast(s32) (a + 1);",
    );
}

#[test]
fn a_float_assigned_to_an_integer_is_cast() {
    fixes_to(
        "c: s32 = b;",
        "type mismatch: expected `s32`, found `float32`",
        "convert with `cast(s32)`, which drops the fraction",
        "c: s32 = cast(s32) b;",
    );
}

#[test]
fn a_call_argument_is_wrapped_in_a_cast() {
    fixes_to(
        "c := take(a);",
        "in call to `take`: argument of type `s64` does not match parameter type `s32`",
        "convert with `cast(s32)` if every value fits",
        "c := take(cast(s32) a);",
    );
}

#[test]
fn a_literal_is_wrapped_without_parentheses() {
    fixes_to(
        "c: s32 = .5;",
        "type mismatch: expected `s32`, found `float64`",
        "convert with `cast(s32)`, which drops the fraction",
        "c: s32 = cast(s32) .5;",
    );
    fixes_to(
        "s: *string = \"x\";",
        "type mismatch: expected `*string`, found `string`",
        "this is the value itself: take its address with `*value`",
        "s: *string = *\"x\";",
    );
}

#[test]
fn an_indexed_element_is_wrapped_without_parentheses() {
    fixes_to(
        "xs: [2] s64; c: s32 = xs[1];",
        "type mismatch: expected `s32`, found `s64`",
        "convert with `cast(s32)` if every value fits",
        "xs: [2] s64; c: s32 = cast(s32) xs[1];",
    );
}

#[test]
fn a_pointer_where_its_value_is_expected_is_dereferenced() {
    fixes_to(
        "p := *a; c: s64 = p;",
        "type mismatch: expected `s64`, found `*s64`",
        "this is a pointer to the value: dereference it with `value.*`",
        "p := *a; c: s64 = p.*;",
    );
}

#[test]
fn a_value_where_its_pointer_is_expected_gets_its_address_taken() {
    fixes_to(
        "p: *s64 = a;",
        "type mismatch: expected `*s64`, found `s64`",
        "this is the value itself: take its address with `*value`",
        "p: *s64 = *a;",
    );
}

#[test]
fn an_integer_used_as_a_bool_is_compared_with_zero() {
    fixes_to(
        "c: bool = a;",
        "type mismatch: expected `bool`, found `s64`",
        "compare instead: `value != 0`",
        "c: bool = a != 0;",
    );
}

#[test]
fn an_integer_operand_of_another_signedness_is_cast_alone() {
    // The error points at the operand, so the edit leaves the other one as it is.
    fixes_to(
        "v: s64 = 2; c := u + v;",
        "type mismatch: expected `u64`, found `s64`",
        "convert with `cast(u64)` if every value fits",
        "v: s64 = 2; c := u + cast(u64) v;",
    );
}

#[test]
fn a_bool_meeting_a_number_is_cast_to_the_number() {
    fixes_to(
        "c := k + a;",
        "type mismatch: `bool` and `s64` cannot be combined",
        "convert the left operand with `cast(s64)`",
        "c := cast(s64) k + a;",
    );
    fixes_to(
        "c := b * k;",
        "type mismatch: `float32` and `bool` cannot be combined",
        "convert the right operand with `cast(float32)`",
        "c := b * cast(float32) k;",
    );
}

#[test]
fn an_integer_variable_compares_with_a_float_variable() {
    let source =
        program("n: s32 = 1; d: float64 = 2; c := a < b; e := b == a; f := n >= b; g := a >= d;");

    assert!(compile(&source).0.is_ok());
}

#[test]
fn an_integer_that_fits_a_float_compares_with_it() {
    let source = program("n: s16 = 1; w: s32 = 1; d: float64 = 2; c := n >= b; e := w < d;");

    assert!(compile(&source).0.is_ok());
}

#[test]
fn a_literal_compares_with_either_kind_of_number() {
    let source = program("c := a < 2; d := b > 1; e := 3 == b; f := 1.5 > a;");

    assert!(compile(&source).0.is_ok());
}

#[test]
fn a_binary_operand_with_no_conversion_has_no_cast_suggestion() {
    let d = error_of(&program("s := \"x\"; c := a + s;"));

    assert_eq!(
        d.message,
        "type mismatch: `s64` and `string` cannot be combined"
    );
    assert!(d.suggestions().is_empty());
}

#[test]
fn extra_return_values_are_dropped() {
    let source =
        format!("{PRELUDE}two :: () -> s64 {{\n    return 1, 2;\n}}\nmain :: () {{ two(); }}\n");
    let d = error_of(&source);

    assert_eq!(d.message, "too many return values (procedure returns 1)");
    assert_eq!(d.help, ["the procedure returns `s64`"]);
    assert_eq!(d.suggestions()[0].title, "return only the first 1 value");
    let fixed = applied(&source, &d, 0);

    assert!(fixed.contains("return 1;"), "{fixed}");
    assert!(compile(&fixed).0.is_ok());
}

#[test]
fn a_value_returned_from_a_procedure_without_results_is_dropped() {
    let source = format!("{PRELUDE}none :: () {{\n    return 5;\n}}\nmain :: () {{ none(); }}\n");
    let d = error_of(&source);

    assert_eq!(d.message, "too many return values (procedure returns 0)");
    assert_eq!(d.help, ["the procedure returns nothing"]);
    assert_eq!(d.suggestions()[0].title, "return without a value");
    let fixed = applied(&source, &d, 0);

    assert!(fixed.contains("return;"), "{fixed}");
    assert!(compile(&fixed).0.is_ok());
}

#[test]
fn a_value_returned_from_a_macro_without_results_is_dropped() {
    let source = format!(
        "{PRELUDE}double :: (n: s64) #expand {{\n    return n * 2;\n}}\nmain :: () {{ double(21); }}\n"
    );
    let d = error_of(&source);

    assert_eq!(d.message, "too many return values (macro returns 0)");
    assert_eq!(d.help, ["the macro returns nothing"]);
    assert_eq!(d.suggestions()[0].title, "return without a value");
    let fixed = applied(&source, &d, 0);

    assert!(fixed.contains("return;"), "{fixed}");
    assert!(compile(&fixed).0.is_ok());
}

#[test]
fn a_missing_return_value_names_the_result_types() {
    let source = format!(
        "{PRELUDE}pair :: () -> s64, string {{\n    return;\n}}\nmain :: () {{ pair(); }}\n"
    );
    let d = error_of(&source);

    assert_eq!(d.message, "missing return value");
    assert_eq!(d.help, ["the procedure returns `s64`, `string`"]);
}

#[test]
fn looping_over_a_number_suggests_a_range() {
    fixes_to(
        "for a { }",
        "cannot iterate over a value of type s64",
        "to repeat a times, loop over a range: `for 0..a - 1`",
        "for 0..a - 1 { }",
    );
    fixes_to(
        "for a + 1 { }",
        "cannot iterate over a value of type s64",
        "to repeat a + 1 times, loop over a range: `for 0..(a + 1) - 1`",
        "for 0..(a + 1) - 1 { }",
    );
    fixes_to(
        "p := P.{}; for (p).x { }",
        "cannot iterate over a value of type s64",
        "to repeat (p).x times, loop over a range: `for 0..(p).x - 1`",
        "p := P.{}; for 0..(p).x - 1 { }",
    );
}

/// A visible `for_expansion` for another type is not a candidate: the error says none is
/// visible for this type and points at the one that is, with the type it takes.
#[test]
fn looping_with_only_another_types_expansion_visible_says_what_it_takes() {
    let source = format!(
        "{PRELUDE}For_Flags :: u32;
for_expansion :: (q: *Q, body: Code, flags: For_Flags) #expand {{ #insert body; }}
main :: () {{ for P.{{}} {{ }} }}
"
    );
    let d = error_of(&source);

    assert_eq!(
        d.message,
        "no `for_expansion` is visible for iterating over P"
    );
    assert!(
        d.notes
            .iter()
            .any(|(_, note)| note == "this `for_expansion` iterates over `*Q`, not `P`"),
        "{:?}",
        d.notes
    );
}

#[test]
fn looping_over_a_struct_says_where_to_define_the_expansion() {
    let d = error_of(&program("for P.{} { }"));

    assert_eq!(
        d.message,
        "no `for_expansion` is visible for iterating over P"
    );
    assert_eq!(
        d.help,
        [
            "define `for_expansion` for `P` in a visible scope, or iterate over one of its array members"
        ]
    );
    assert!(d.suggestions().is_empty());
}

#[test]
fn dereferencing_a_value_that_is_not_a_pointer_removes_the_dereference() {
    fixes_to(
        "c := a.*;",
        "cannot dereference a value of type s64",
        "`a` is not a pointer: remove the dereference",
        "c := a;",
    );
}

#[test]
fn calling_a_numeric_type_suggests_a_cast() {
    fixes_to(
        "c := s32(a);",
        "cannot call the type `s32`",
        "to convert a value to `s32`, write `cast(s32) a`",
        "c := cast(s32) a;",
    );
    fixes_to(
        "c := float(a + 1);",
        "cannot call the type `float32`",
        "to convert a value to `float32`, write `cast(float32) (a + 1)`",
        "c := cast(float32) (a + 1);",
    );
}

#[test]
fn indexing_and_conditions_say_what_is_accepted() {
    let d = error_of(&program("c := a[0];"));

    assert_eq!(d.message, "cannot index a value of type s64");
    assert_eq!(d.help, ["only arrays, strings and pointers can be indexed"]);
    let d = error_of(&program("if P.{} { }"));

    assert_eq!(d.message, "a value of type P cannot be used as a condition");
    assert_eq!(
        d.help,
        [
            "a condition is a bool, a number, a pointer, a string or an array: test or compare a member instead"
        ]
    );
}

#[test]
fn a_constant_out_of_range_for_a_cast_suggests_truncation() {
    let source = program("c := cast(u8) 300;");
    let d = error_of(&source);

    assert!(d.message.starts_with("constant 300 is out of range for u8"));
    assert_eq!(
        d.suggestions()[0].title,
        "to keep the low bits, write `cast,trunc(u8)`"
    );
    let fixed = applied(&source, &d, 0);

    assert!(fixed.contains("c := cast,trunc(u8) 300;"), "{fixed}");
    assert!(compile(&fixed).0.is_ok());
}

#[test]
fn a_named_negative_constant_is_range_checked_like_a_literal() {
    let d = error_of(&program("X :: -1; c := cast(u64) X;"));

    assert!(
        d.message.starts_with("constant -1 is out of range for u64"),
        "{}",
        d.message
    );
    // A named complement still stands for the bits it spells.
    assert!(compile(&program("X :: ~0; c := cast(u64) X;")).0.is_ok());
}

#[test]
fn a_cast_between_aggregates_of_one_size_suggests_force() {
    let source = program("p := P.{}; c := cast(Q) p;");
    let d = error_of(&source);

    assert_eq!(d.message, "cannot cast P to Q");
    assert_eq!(
        d.suggestions()[0].title,
        "both have the same size: `cast,force` reinterprets the bytes"
    );
    let fixed = applied(&source, &d, 0);

    assert!(fixed.contains("c := cast,force(Q) p;"), "{fixed}");
    assert!(compile(&fixed).0.is_ok());
}

#[test]
fn a_cast_with_no_conversion_says_what_to_do_instead() {
    let d = error_of(&program("c := cast(s64) P.{};"));

    assert_eq!(d.message, "cannot cast P to s64");
    assert_eq!(
        d.help,
        ["P holds several values: cast one of its members to s64 instead"]
    );
    let d = error_of(&program("c := cast(P) a;"));

    assert_eq!(d.message, "cannot cast s64 to P");
    assert_eq!(
        d.help,
        ["build a P from its members with a struct literal instead: `P.{...}`"]
    );
}

#[test]
fn a_paired_assignment_wraps_the_value_not_the_target() {
    fixes_to(
        "x: s32 = 0; y: s32 = 0; x, y = a, 1;",
        "type mismatch: expected `s32`, found `s64`",
        "convert with `cast(s32)` if every value fits",
        "x: s32 = 0; y: s32 = 0; x, y = cast(s32) a, 1;",
    );
}

#[test]
fn one_value_of_a_call_is_not_wrapped() {
    let source = program(
        "pair :: () -> s64, s64 { return 1, 2; }\n    x: s32 = 0; y: s32 = 0; x, y = pair();",
    );
    let d = error_of(&source);

    assert!(d.message.starts_with("type mismatch"), "{}", d.message);
    // The call gives both values: wrapping it would not convert one.
    assert!(d.suggestions().is_empty(), "{:?}", d.suggestions());
    assert_eq!(d.help, ["convert with `cast(s32)` if every value fits"]);
    assert_eq!(
        &source[d.span.start as usize..d.span.end as usize],
        "pair()"
    );
}

#[test]
fn a_parenthesised_base_is_wrapped_as_a_whole() {
    fixes_to(
        "p := P.{}; c: s32 = (p).x;",
        "type mismatch: expected `s32`, found `s64`",
        "convert with `cast(s32)` if every value fits",
        "p := P.{}; c: s32 = cast(s32) (p).x;",
    );
}

#[test]
fn a_parenthesised_expression_keeps_its_parentheses() {
    fixes_to(
        "c: s32 = (a + 1);",
        "type mismatch: expected `s32`, found `s64`",
        "convert with `cast(s32)` if every value fits",
        "c: s32 = cast(s32) (a + 1);",
    );
}

#[test]
fn a_chained_assignment_lists_its_variables() {
    let message = "an assignment has no value";

    fixes_to(
        "c, d: s64; a = c = d = 12;",
        message,
        "to give them all the same value, write `a, c, d = 12;`",
        "c, d: s64; a, c, d = 12;",
    );
    // A compound assignment in the chain changes one variable, so no list says the same.
    let d = error_of(&program("c: s64; a = c += 12;"));

    assert!(d.message.starts_with(message), "{}", d.message);
    assert!(d.suggestions().is_empty());
}

/// A plain `using` member does not convert. Wherever one would have to, the help marks it `#as`,
/// and the program then compiles.
#[test]
fn a_using_member_is_marked_as_where_the_struct_should_convert() {
    const TYPES: &str = "Entity :: struct { id: int; }
Pool :: struct(T: Type) { v: T; }
by_value :: (e: Entity) {}
by_pointer :: (e: *Entity) {}
restricted :: (e: *$T/Entity) {}
instance :: (p: *Pool($T)) {}
";

    let entity = "Player :: struct { using entity: Entity; }\n";
    let pool = "Player :: struct { using,except(v) entity: Pool(int); }\n";
    let deep =
        "Inner :: struct { using entity: Entity; }\nPlayer :: struct { #as using inner: Inner; }\n";

    for (player, body) in [
        (entity, "by_value(p);"),
        (entity, "by_pointer(*p);"),
        (entity, "restricted(*p);"),
        (entity, "e: Entity = p;"),
        (entity, "e: *Entity = *p;"),
        (entity, "e := cast(Entity) p;"),
        (deep, "by_pointer(*p);"),
        (pool, "instance(*p);"),
    ] {
        let source = format!("{TYPES}{player}main :: () {{ p: Player; {body} }}\n");
        let d = error_of(&source);
        let suggestion = &d.suggestions()[0];

        assert!(
            suggestion
                .title
                .starts_with("`using` only brings in the names of `entity`; mark it `#as`"),
            "{body}: {}",
            suggestion.title
        );
        let fixed = applied(&source, &d, 0);

        assert!(fixed.contains("#as entity:"), "{fixed}");
        assert!(compile(&fixed).0.is_ok(), "{fixed}");
    }
}

#[test]
fn an_overload_says_which_using_member_lacks_as() {
    let d = error_of(
        "Entity :: struct { id: int; }
Player :: struct { using entity: Entity; }
take :: (e: *Entity) {}
take :: (s: string) {}
main :: () { p: Player; take(*p); }
",
    );

    assert!(
        d.notes
            .iter()
            .any(|(_, note)| note.contains("`entity` has `using` but not the `#as` that converts")),
        "{:?}",
        d.notes
    );
}
