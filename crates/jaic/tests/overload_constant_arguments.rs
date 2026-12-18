//! An argument that is an untyped constant (`SIZE - 10`) is matched against each overload by its
//! own conversion cost, as a literal is: a float parameter of one candidate does not make it a
//! float for the others.
//!
//! Ours: which overload an untyped constant argument picks
use test_support::compiler::compile_source;

fn accepts(source: &str) {
    let (c, result) = compile_source(source);

    if let Err(error) = result {
        panic!("{source}: {}", error.render(&c.src.sources));
    }
}

const HEADER: &str = "
SIZE :: 96;
TYPED :: cast(s64) 96;
R :: struct { a: s64; }
";

/// `at` overloaded in one scope; `arg` is the second argument of each call.
fn same_scope(arg: &str, want: i64) -> String {
    format!(
        "{HEADER}
        at :: (r: R, t: float) -> float {{ return t; }}
        at :: (e: *s64, x: s64, y: s64) -> s64 {{ return x + y; }}
        run :: () -> s64 {{ v := 1; return at(*v, {arg}, SIZE / 2); }}
        got :: #run run();
        #assert(got == {want});"
    )
}

/// A local `at` beside a global one.
fn nested_scope(arg: &str, want: i64) -> String {
    format!(
        "{HEADER}
        at :: (r: R, t: float) -> float {{ return t; }}
        run :: () -> s64 {{
            at :: (e: *s64, x: s64, y: s64) -> s64 {{ return x + y; }}
            v := 1;
            return at(*v, {arg}, SIZE / 2);
        }}
        got :: #run run();
        #assert(got == {want});"
    )
}

#[test]
fn constant_arithmetic_is_not_made_a_float_by_another_overload() {
    for (arg, want) in [
        ("SIZE - 10", 134),
        ("SIZE / 5 * 5", 143),
        ("-SIZE", -48),
        ("10", 58),
        ("96 - 10", 134),
        ("TYPED - 10", 134),
        ("SIZE", 144),
    ] {
        accepts(&same_scope(arg, want));
        accepts(&nested_scope(arg, want));
    }
}

#[test]
fn constant_arithmetic_with_as_many_arguments_as_the_float_overload() {
    accepts(&format!(
        "{HEADER}
        at :: (r: R, t: float) -> float {{ return t; }}
        at :: (e: *s64, x: s64) -> s64 {{ return x; }}
        run :: () -> s64 {{ v := 1; return at(*v, SIZE - 10) + at(*v, SIZE / 5); }}
        got :: #run run();
        #assert(got == 86 + 19);"
    ));
}

#[test]
fn an_integer_constant_picks_the_integer_overload_of_a_float_and_an_integer_one() {
    accepts(&format!(
        "{HEADER}
        pick :: (t: float) -> s64 {{ return 1; }}
        pick :: (n: s64) -> s64 {{ return 2; }}
        got :: #run pick(SIZE - 10) * 10 + pick(96 - 10);
        #assert(got == 22);"
    ));
}

#[test]
fn a_procedure_that_is_not_overloaded_takes_constant_arithmetic() {
    accepts(&format!(
        "{HEADER}
        g :: (e: *s64, x: s64, y: s64) -> s64 {{ return x + y; }}
        run :: () -> s64 {{ v := 1; return g(*v, SIZE - 10, SIZE / 2); }}
        got :: #run run();
        #assert(got == 134);"
    ));
}
