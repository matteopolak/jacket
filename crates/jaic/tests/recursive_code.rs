//! Compile-time evaluation that needs itself (`Code`, `#modify`) is reported, not followed until
//! the stack ends.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::compiler::compile_with_stdlib;

fn error_of(source: &str) -> String {
    let (compiler, result) = compile_with_stdlib(source);

    result
        .map_err(|error| error.render(&compiler.src.sources))
        .expect_err(source)
}

#[test]
fn code_that_inserts_itself_is_reported() {
    for source in [
        "main :: () { A :: #code #insert A; #insert A; }",
        "A :: #code #insert A; main :: () { #insert A; }",
        "A :: #code 1 + #insert A; main :: () { x := #insert A; }",
        "A :: #code #insert b; b :: #code #insert A; main :: () { #insert A; }",
        "main :: () { A :: #code { #insert A; }; #insert A; }",
        "main :: () { A :: #code { defer #insert A; }; #insert A; }",
        "S :: struct { A :: #code { #insert A; }; #insert A; } main :: () { s: S; }",
        "A :: #code { #insert A; }; #insert A; main :: () {}",
        "A :: #code { g :: () { #insert A; } g(); }; main :: () { #insert A; }",
        "A :: #code { f := (a: int) -> int { #insert A; return a; }; }; main :: () { #insert A; }",
        "x :: #code { S :: struct { #insert x; }; s: S; }; main :: () { #insert x; }",
    ] {
        let error = error_of(source);

        assert!(
            error.contains("nested more than 256 deep"),
            "{source}\n{error}"
        );
    }
}

#[test]
fn code_typed_by_its_own_type_is_reported() {
    let error = error_of("C :: #code C.type; main :: () { x: C.type; }");

    assert!(error.contains("depends on itself"), "{error}");
}

#[test]
fn a_modify_block_may_be_run_again_for_other_arguments() {
    // Running the block for `S(H)` describes `H`, whose layout needs `S(int)` and so the block.
    let source = "S :: struct(T: Type) #modify { return true; } { x: T; }\n\
                  H :: struct { inner: S(int); }\n\
                  main :: () { s: S(H); }";
    let (compiler, result) = compile_with_stdlib(source);

    if let Err(error) = result {
        panic!("{}", error.render(&compiler.src.sources));
    }
}

#[test]
fn a_modify_block_that_needs_itself_is_reported() {
    for source in [
        "f :: (x: $T) #modify { f(2); return true; } {} main :: () { f(1.0); }",
        "f :: (x: $T) #modify { f(2.0); return true; } {} main :: () { f(1.0); }",
        "S :: struct(T: Type) #modify { s: S(float); return true; } { x: T; }\n\
         main :: () { s: S(float); }",
    ] {
        let error = error_of(source);

        assert!(error.contains("needs itself"), "{source}\n{error}");
    }
}
