//! An integer and a float compare under the conversion arithmetic uses: the integer becomes the float.
//!
//! Cites: [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:04:08], [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:04:26]
use test_support::compiler::compile_source;

/// Whether `source` compiles.
fn compiles(source: &str) -> bool {
    compile_source(source).1.is_ok()
}

/// The int and float operands every mixed pair is drawn from: variables, typed constants, and
/// untyped literals and constants.
const INTS: [&str; 6] = ["i32v", "i64v", "u8v", "I32C", "3", "IC"];
const FLOATS: [&str; 6] = ["f32v", "f64v", "F32C", "F64C", "1.5", "FC"];

/// A program evaluating `lhs op rhs` with every operand declared.
fn program(lhs: &str, op: &str, rhs: &str) -> String {
    format!(
        "I32C : s32 : 4; IC :: 4; F32C : float32 : 1.5; F64C : float64 : 1.5; FC :: 1.5;
        main :: () {{
            i32v: s32 = 3; i64v: s64 = 3; u8v: u8 = 3; f32v: float32 = 1.5; f64v: float64 = 1.5;
            r := {lhs} {op} {rhs};
        }}"
    )
}

#[test]
fn comparison_accepts_every_integer_and_float_pair_arithmetic_accepts() {
    for int in INTS {
        for float in FLOATS {
            for (lhs, rhs) in [(int, float), (float, int)] {
                if !compiles(&program(lhs, "+", rhs)) {
                    continue;
                }

                for op in ["==", "!=", "<", "<=", ">", ">="] {
                    let source = program(lhs, op, rhs);
                    let (c, result) = compile_source(&source);

                    if let Err(error) = result {
                        panic!(
                            "`{lhs} {op} {rhs}` is rejected though `{lhs} + {rhs}` compiles:\n{}",
                            error.render(&c.src.sources)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn arithmetic_accepts_the_pairs_the_comparison_test_covers() {
    // Guards the test above: it must cover pairs arithmetic accepts, including variable pairs.
    for (lhs, rhs) in [
        ("i32v", "f32v"),
        ("f32v", "i32v"),
        ("i64v", "f64v"),
        ("u8v", "f32v"),
    ] {
        assert!(compiles(&program(lhs, "+", rhs)), "{lhs} + {rhs}");
    }
}

#[test]
fn a_compared_integer_converts_to_the_float() {
    let (c, result) = compile_source(
        "check :: (n: s32, m: s64, f: float32, d: float64) -> bool {
            return n == f && n <= f && n >= f && !(n != f) && !(n < f) && !(n > f)
                && m == d && f == n && d == m && 2 < f + 1 && n < 3.5 && 3.5 > n;
        }
        ok :: #run check(3, 4, 3.0, 4.0);
        #assert ok;
        less :: (n: s32, f: float32) -> bool { return n < f; }
        #assert less(1, 1.5);
        #assert !less(2, 1.5);",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&c.src.sources));
    }
}
