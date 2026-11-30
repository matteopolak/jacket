//! Unary minus applies to signed numbers: an unsigned operand is rejected, a literal is not.
use jaic::diagnostics::Code;
use test_support::compiler::compile_source;

/// Compiles `source`, which must be accepted.
fn accepted(source: &str) {
    let (c, result) = compile_source(source);

    if let Err(error) = result {
        panic!("{}\n{source}", error.render(&c.src.sources));
    }
}

/// Compiles `source`, which must be rejected at the `-` expression `negation`.
fn rejected(source: &str, negation: &str) {
    let (c, result) = compile_source(source);
    let error = result.expect_err(source);
    let rendered = error.render(&c.src.sources);

    assert_eq!(error.code, Code::CannotNegateUnsigned, "{rendered}");
    assert!(
        error
            .message
            .contains("unary minus only applies to signed numbers"),
        "{rendered}"
    );
    assert!(
        c.src.sources.snippet(error.span).starts_with(negation),
        "{rendered}"
    );
}

#[test]
fn an_unsigned_variable_cannot_be_negated() {
    for ty in ["u8", "u16", "u32", "u64"] {
        rejected(&format!("main :: () {{ x: {ty} = 5; y := -x; }}"), "-x");
    }
}

#[test]
fn an_unsigned_constant_cannot_be_negated() {
    rejected("main :: () { y := -(cast(u8) 3); }", "-(cast(u8) 3");
    rejected("C : u32 : 5; main :: () { y := -C; }", "-C");
}

#[test]
fn an_unsigned_value_in_a_larger_expression_cannot_be_negated() {
    rejected("main :: () { x: u32 = 5; y: s64 = 1 + -x; }", "-x");
}

#[test]
fn signed_numbers_and_literals_can_be_negated() {
    accepted(
        "main :: () {
    a: s32 = 5; b: float32 = 1.5; c: u32 = 5;
    x := -5;
    y: s8 = -5;
    z := -a;
    w := -b;
    v := -(cast(s8) 3);
    u := -cast(s64) c;
    t := ~c + 1;
    s := -1.5;
}",
    );
}
