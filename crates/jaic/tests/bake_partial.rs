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

#[test]
fn a_parameter_baked_twice_is_rejected() {
    for source in [
        "f :: (x: int, y: int) {} F :: #bake_arguments f(1, x = 2); main :: () { F(5); }",
        "f :: (a: int, b: int) {} F :: #bake_arguments f(a = 1, a = 2); main :: () { F(5); }",
        "f :: (a: $T) {} F :: #bake_arguments f(T = int, T = float); main :: () {}",
        "S :: struct(N: int) {} T :: #bake_arguments S(N = 1, N = 2); main :: () {}",
    ] {
        let error = check(source).expect_err(source);

        assert!(error.contains("given twice"), "{source}\n{error}");
    }
}
