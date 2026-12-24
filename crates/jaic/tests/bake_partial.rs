//! What `#bake_arguments` and `#bake_constants` accept.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::compiler::compile_with_stdlib;

fn check(source: &str) -> Result<(), String> {
    let (compiler, result) = compile_with_stdlib(source);

    result.map_err(|error| error.render(&compiler.src.sources))
}

#[test]
fn baking_a_type_leaves_a_dollar_parameter_to_the_call() {
    check(
        "g :: (a: $T, $k: int) -> int { return cast(int) a + k; }\n\
         P :: #bake_constants g(T = u8);\n\
         #assert P(100, 3) == 103;\n\
         main :: () {}",
    )
    .unwrap();
}
