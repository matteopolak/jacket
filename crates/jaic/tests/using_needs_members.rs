//! `using` needs something with members, wherever it is written.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::compiler::compile_with_stdlib;

fn check(source: &str) -> Result<(), String> {
    let (compiler, result) = compile_with_stdlib(source);

    result.map_err(|error| error.render(&compiler.src.sources))
}

#[test]
fn using_on_a_number_is_rejected_at_file_scope_and_on_globals() {
    for source in [
        "x := 1; f :: () { using x; } main :: () { f(); }",
        "using x; x := 1; main :: () {}",
        "main :: () { using int; }",
    ] {
        let error = check(source).expect_err(source);

        assert!(error.contains("using-needs-struct"), "{source}\n{error}");
    }
}

#[test]
fn using_an_enum_or_a_global_struct_pointer_is_accepted() {
    check(
        "E :: enum { A; } using E; S :: struct { a: int; } g: *S; using g;\n\
         main :: () { x := A; y := a; }",
    )
    .unwrap();
}
