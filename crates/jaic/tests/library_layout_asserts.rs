//! The layout checks the standard library's bindings write (`#assert size_of(T) == 8`) run when
//! a program uses the type they measure, and for every type under `dead_code_elimination = .NONE`.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::{DeadCode, Options};
use test_support::compiler::compile_virtual_rendered;

/// A library module whose layout check for `Wrong` fails, and one for `Right` that holds.
const LIBRARY: &str = "
Right :: struct { a: s64; }
Wrong :: struct { a: s64; b: s64; }
Offset :: struct { a: s64; b: s64; }

#assert size_of(Right) == 8;
#assert size_of(Wrong) == 8;
#assert offset_of(Offset, \"b\") == 4;
";

fn compile(main: &str, tweak: impl FnOnce(&mut Options)) -> Result<(), String> {
    compile_virtual_rendered(
        &[("/modules/Lib/module.jai", LIBRARY), ("/main.jai", main)],
        "/main.jai",
        |options| {
            options.import_paths = vec!["/modules".into()];
            options.preload_stdlib = Some("/modules".into());
            tweak(options);
        },
    )
}

#[test]
fn a_check_of_a_type_the_program_uses_runs() {
    let error = compile("#import \"Lib\"; main :: () { w: Wrong; w.a = 1; }", |_| {})
        .expect_err("`Wrong` is used, so its check fails");

    assert!(error.contains("size_of(Wrong) == 8"), "{error}");
}

#[test]
fn a_check_of_an_offset_runs_when_the_type_is_used() {
    let error = compile(
        "#import \"Lib\"; main :: () { o: Offset; o.a = 1; }",
        |_| {},
    )
    .expect_err("`Offset` is used, so its check fails");

    assert!(error.contains("offset_of(Offset"), "{error}");
}

#[test]
fn a_check_of_a_type_nothing_uses_waits() {
    compile("#import \"Lib\"; main :: () { r: Right; r.a = 1; }", |_| {})
        .expect("only `Right` is used, and its check holds");
}

#[test]
fn every_check_runs_when_the_whole_library_is_checked() {
    let error = compile(
        "#import \"Lib\"; main :: () { r: Right; r.a = 1; }",
        |options| options.dead_code = DeadCode::None,
    )
    .expect_err("no dead code elimination checks `Wrong` too");

    assert!(error.contains("size_of(Wrong) == 8"), "{error}");
}
