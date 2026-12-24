//! A `return` may not leave a deferred statement, however it got there.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::compiler::compile_with_stdlib;

fn check(source: &str) -> Result<(), String> {
    let (compiler, result) = compile_with_stdlib(source);

    result.map_err(|error| error.render(&compiler.src.sources))
}

#[test]
fn a_return_a_macro_code_or_insert_brings_into_a_defer_is_rejected() {
    for source in [
        "d :: () #expand { return,invoker 3; }\nf :: () -> int { defer d(); return 1; }\nmain :: () { f(); }",
        "f :: () -> int { defer #insert \"return 5;\"; return 1; }\nmain :: () { f(); }",
        "d :: (c: Code) #expand { defer #insert c; }\n\
         f :: () -> int { d(#code return 5); return 1; }\nmain :: () { f(); }",
    ] {
        let error = check(source).expect_err(source);

        assert!(error.contains("return-in-defer"), "{source}\n{error}");
    }
}

#[test]
fn a_macro_in_a_defer_may_return_from_itself() {
    check(
        "g :: () -> int #expand { return 2; }\n\
         m :: () #expand { defer g(); }\n\
         f :: () -> int { defer g(); m(); return 1; }\n\
         main :: () { f(); }",
    )
    .unwrap();
}
