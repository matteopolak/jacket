//! Spellings that public code still uses and that mean what the current ones do.
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn context_is_the_older_spelling_of_the_context_type() {
    let result = outcome(
        "saved: Context;
        take :: (c: *Context) {}
        main :: () { take(*saved); #assert(size_of(Context) == size_of(#Context)); }",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn a_context_declared_in_scope_is_not_the_context_type() {
    let result = outcome(
        "Context :: struct { frames: s32; }
        main :: () { c: Context; c.frames = 1; #assert(size_of(Context) == 4); }",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn a_semicolon_before_else_in_a_static_ifx_is_accepted() {
    let result = outcome(
        "View :: #ifx true then string; else float;
        N :: #ifx false then 1; else 2;
        #assert(N == 2);
        main :: () { v: View = \"a\"; }",
    );

    assert_eq!(result, Ok(()));
}
