//! A call that gives every parameter a value is taken by the overload that needs no default
//! over one that fills some from defaults.
//!
//! Cites: [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18], [@jblow-stream-2023-03-29-programming-language-q, 0:59:59]
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn the_overload_that_needs_no_default_wins() {
    let result = outcome(
        "draw :: (a: s32, b: s32) -> s32 { return 1; }
        draw :: (a: s32, b: s32, angle: float = 0, scale: float = 1) -> s32 { return 2; }
        exact :: #run draw(1, 2);
        defaulted :: #run draw(1, 2, 3.0);
        #assert(exact == 1 && defaulted == 2);",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn the_order_of_the_declarations_does_not_matter() {
    let result = outcome(
        "draw :: (a: s32, b: s32, angle: float = 0) -> s32 { return 2; }
        draw :: (a: s32, b: s32) -> s32 { return 1; }
        exact :: #run draw(1, 2);
        #assert(exact == 1);",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn two_overloads_that_default_alike_stay_ambiguous() {
    let message = outcome(
        "draw :: (p: *s32, n: s32 = 0) {}
        draw :: (p: *u8, n: s32 = 0) {}
        main :: () { draw(null); }",
    )
    .expect_err("ambiguous");

    assert!(
        message.contains("is ambiguous for these arguments"),
        "{message}"
    );
}
