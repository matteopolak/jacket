//! An integer becomes a float by itself only as an operand beside a float: an assignment, an
//! argument or a result needs a cast.
//!
//! Cites: [@jblow-stream-2020-12-04-compiler-lets-do-math-functions-then, 0:23:30], [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:17:36]
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

const TYPES: [&str; 7] = ["u8", "s8", "s16", "u16", "s32", "u32", "s64"];

#[test]
fn an_integer_variable_needs_a_cast_to_be_stored_as_a_float() {
    for integer in TYPES {
        for float in ["float32", "float64"] {
            for body in [
                format!("f: {float} = n;"),
                format!("f: {float}; f = n;"),
                "take(n);".to_owned(),
            ] {
                let source =
                    format!("take :: (x: {float}) {{}} main :: () {{ n: {integer} = 3; {body} }}");
                let message = outcome(&source).expect_err(&source);

                assert!(
                    message.contains("mismatch") || message.contains("does not match"),
                    "{source}: {message}"
                );
            }

            let cast = format!("main :: () {{ n: {integer} = 3; f: {float} = xx n; }}");

            outcome(&cast).unwrap_or_else(|message| panic!("{cast}: {message}"));
        }
    }
}

#[test]
fn an_integer_operand_beside_a_float_converts() {
    for integer in TYPES {
        for float in ["float32", "float64", "float16"] {
            let source = format!(
                "check :: () -> bool {{
                    n: {integer} = 3; f: {float} = 1.5;
                    #assert type_of(n * f) == {float};
                    f += n;
                    return f == 4.5 && n * f == 13.5 && f > n;
                }}
                #assert check();"
            );

            outcome(&source).unwrap_or_else(|message| panic!("{source}: {message}"));
        }
    }
}
