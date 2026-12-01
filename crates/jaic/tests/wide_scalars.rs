//! `s128`, `u128`, `float128` and `float16`: folded constants, `#run` and interpreted code agree
//! (`tests/compiler/semantics/wide-scalars.jai`).
// rules: num.24 num.27 num.29 num.30
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/wide-scalars.jai");

fn compiles(source: &str) {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

fn rejected(source: &str) -> String {
    let mut c = compiler();

    c.compile_sources(&[ProgramSource::String(source.into())])
        .expect_err("the program is rejected")
        .message
}

#[test]
fn wide_scalars_fold_run_and_interpret_alike() {
    compiles(&format!(
        "{SOURCE}\n#assert(check() == 0);\nmain :: () {{}}"
    ));
}

#[test]
fn a_negative_constant_does_not_fit_u128() {
    let message = rejected("main :: () { x: u128 = -1; }");

    assert!(message.contains("does not fit in u128"), "{message}");
}

#[test]
fn a_u128_cannot_be_negated() {
    let message = rejected("f :: (x: u128) -> u128 { return -x; } main :: () {}");

    assert!(message.contains("signed"), "{message}");
}

#[test]
fn s64_does_not_convert_to_u128_implicitly() {
    let message = rejected("f :: (x: s64) -> u128 { return x; } main :: () {}");

    assert!(message.contains("u128"), "{message}");
}

#[test]
fn integers_widen_into_s128_and_floats_into_float128() {
    compiles(
        "f :: (a: s64, b: u64, c: s8) -> s128 { x: s128 = a; return x + b + c; }
        g :: (a: u32, b: u64) -> u128 { return a + b; }
        h :: (a: float64, b: s64, c: float32) -> float128 { return a + b + c; }
        #assert(f(-1, 2, -3) == -2);
        #assert(g(1, 2) == 3);
        #assert(h(0.5, 2, 0.25) == 2.75);
        main :: () {}",
    );
}

#[test]
fn an_s64_overload_wins_over_an_s128_one_for_a_literal() {
    compiles(
        "f :: (x: s64) -> s64 { return 1; }
        f :: (x: s128) -> s64 { return 2; }
        #assert(f(5) == 1);
        main :: () {}",
    );
}

#[test]
fn float128_needs_a_cast_to_become_float64() {
    let message = rejected("f :: (x: float128) -> float64 { return x; } main :: () {}");

    assert!(message.contains("float128"), "{message}");
}

#[test]
fn a_constant_division_by_zero_is_an_error() {
    let message = rejected("X : s128 : 1; Y :: X / 0;");

    assert!(message.contains("division by zero"), "{message}");
}

#[test]
fn float16_widens_implicitly_and_narrows_only_by_cast() {
    compiles(
        "f :: (h: float16) -> float32 { return h; }
        g :: (h: float16) -> float128 { return h; }
        k :: (x: float32, h: float16) -> float32 { return x + h; }
        n :: (x: float64) -> float16 { return cast(float16) x; }
        #assert(f(0.5) == 0.5 && g(0.25) == 0.25 && k(1, 0.5) == 1.5);
        #assert(n(1.0 / 3.0) == cast(float16) (1.0 / 3.0));
        main :: () {}",
    );

    let message = rejected("f :: (x: float32) -> float16 { return x; } main :: () {}");

    assert!(message.contains("float16"), "{message}");

    let message = rejected("f :: (x: s32) -> float16 { return x; } main :: () {}");

    assert!(message.contains("float16"), "{message}");
}

#[test]
fn cast_force_reads_a_float16_as_its_bits() {
    compiles(
        "bits :: (h: float16) -> u16 { return cast,force(u16) h; }
        half :: (b: u16) -> float16 { return cast,force(float16) b; }
        ONE :: cast,force(u16) cast(float16) 1;
        #assert(ONE == 0x3c00 && bits(-2) == 0xc000);
        #assert(half(0x3555) == cast(float16) (1.0 / 3.0));
        main :: () {}",
    );
}

#[test]
fn a_float16_cannot_cross_the_c_abi_by_value() {
    let message = rejected(
        "f :: (h: float16) -> float16 #foreign libc \"half\";
        libc :: #system_library \"libc\";
        main :: () { f(1); }",
    );

    assert!(message.contains("float16"), "{message}");
}
