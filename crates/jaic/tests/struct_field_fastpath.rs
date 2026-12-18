//! Struct field types and constant size asserts: what a field's builtin type name means when a
//! declaration shadows it, what a failing `#assert` says, and the offsets `offset_of` reports
//! through nested and `using` members.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// Compiles `source`: `Ok` when it checks, else the rendered error.
fn compile(source: &str) -> Result<(), String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    // The sizes and offsets asserted below are those of a 64-bit target, whatever the host is.
    jaic::target::select_os_cpu(&mut options, None, Some(jaic::target::TargetCpu::X64));

    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    compiler
        .compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|error| error.render(&compiler.src.sources).replace('\\', "/"))
}

fn accepted(source: &str) {
    if let Err(text) = compile(source) {
        panic!("expected {source:?} to check, got:\n{text}");
    }
}

/// The headline of the error `source` gives.
fn headline(source: &str) -> String {
    let text = compile(source).expect_err("expected an error");

    let line = text
        .lines()
        .find(|line| line.contains("error["))
        .unwrap_or_default();

    line[line.find("error[").unwrap_or(0)..].to_string()
}

#[test]
fn a_module_cannot_declare_a_builtin_type_name() {
    assert!(
        headline("s32 :: u8;\nS :: struct { a: s32; }\nmain :: () { }")
            .starts_with("error[shadows-builtin-type]")
    );
}

#[test]
fn a_struct_constant_hides_a_builtin_type_name_in_a_field() {
    accepted(
        r"S :: struct { u8 :: s64; a: u8; }
#assert(size_of(S) == 8);
main :: () { }",
    );
}

#[test]
fn a_constant_of_a_using_field_hides_a_builtin_type_name() {
    accepted(
        r"Inner :: struct { u8 :: s64; }
S :: struct { using i: Inner; a: u8; }
#assert(size_of(S) == 8);
main :: () { }",
    );
}

#[test]
fn a_constant_of_the_enclosing_procedure_hides_a_builtin_type_name() {
    accepted(
        r"main :: () {
    s32 :: s64;
    S :: struct { a: s32; }
    #assert(size_of(S) == 8);
}",
    );
}

#[test]
fn a_parameter_of_a_polymorphic_struct_hides_a_builtin_type_name() {
    accepted(
        r"Box :: struct($u8: Type) { a: u8; }
#assert(size_of(Box(s64)) == 8);
main :: () { }",
    );
}

#[test]
fn an_unshadowed_builtin_name_keeps_its_size() {
    accepted(
        r#"S :: struct { a: u8; b: s32; c: s64; d: string; e: float32; f: bool; }
#assert(size_of(S) == 40);
#assert(offset_of(S, "b") == 4);
#assert(align_of(S) == 8);
main :: () { }"#,
    );
}

#[test]
fn a_size_that_differs_says_so() {
    assert_eq!(
        headline("S :: struct { a: s32; }\n#assert(size_of(S) == 8);\nmain :: () { }"),
        "error[static-assert]: #assert failed: `(size_of(S) == 8)` is false",
    );
}

#[test]
fn an_offset_that_differs_says_so() {
    assert_eq!(
        headline(
            "S :: struct { a: s32; b: s32; }\n#assert(offset_of(S, \"b\") == 8);\nmain :: () { }"
        ),
        "error[static-assert]: #assert failed: `(offset_of(S, \"b\") == 8)` is false",
    );
}

#[test]
fn an_alignment_that_differs_says_so() {
    assert_eq!(
        headline("S :: struct { a: s32; }\n#assert(align_of(S) == 8);\nmain :: () { }"),
        "error[static-assert]: #assert failed: `(align_of(S) == 8)` is false",
    );
}

#[test]
fn a_failing_assert_with_a_message_reports_the_message() {
    assert_eq!(
        headline(
            "S :: struct { a: s32; }\n#assert(size_of(S) == 8, \"S is not 8 bytes\");\nmain :: () { }"
        ),
        "error[static-assert]: #assert failed: S is not 8 bytes",
    );
}

#[test]
fn a_failing_assert_inside_a_struct_body_says_so() {
    assert_eq!(
        headline("S :: struct { a: s32; #assert(size_of(s32) == 8); }\nmain :: () { }"),
        "error[static-assert]: #assert failed: `(size_of(s32) == 8)` is false",
    );
}

#[test]
fn offsets_through_nested_members_add_up() {
    accepted(
        r#"Inner :: struct { x: u8; y: s32; }
Mid :: struct { pad: u8; inner: Inner; }
Outer :: struct { a: s64; mid: Mid; }
#assert(offset_of(Inner, "y") == 4);
#assert(offset_of(Mid, "inner.y") == 8);
#assert(offset_of(Outer, "mid.inner.y") == 16);
#assert(offset_of(Outer, "mid.inner.x") == 12);
#assert(offset_of(Outer.a) == 0);
main :: () { }"#,
    );
}

#[test]
fn offsets_through_using_members_are_those_of_the_member() {
    accepted(
        r#"Base :: struct { id: s32; flags: u8; }
Derived :: struct { header: s64; using base: Base; extra: s32; }
Marked :: struct { header: s64; using #as base: Base; extra: s32; }
#assert(offset_of(Derived, "id") == 8);
#assert(offset_of(Derived, "flags") == 12);
#assert(offset_of(Derived, "base.flags") == 12);
#assert(offset_of(Marked, "id") == 8);
#assert(offset_of(Marked, "extra") == 16);
#assert(size_of(Marked) == 24);
main :: () { }"#,
    );
}

#[test]
fn a_wrong_offset_through_a_nested_member_says_so() {
    assert_eq!(
        headline(
            "Inner :: struct { x: u8; y: s32; }\nOuter :: struct { a: s64; inner: Inner; }\n#assert(offset_of(Outer, \"inner.y\") == 8);\nmain :: () { }"
        ),
        "error[static-assert]: #assert failed: `(offset_of(Outer, \"inner.y\") == 8)` is false",
    );
}

#[test]
fn a_member_with_no_fixed_offset_is_an_error_not_a_false_assert() {
    let text =
        compile("S :: struct { a: s32; }\n#assert(offset_of(S, \"b\") == 0);\nmain :: () { }")
            .expect_err("expected an error");

    assert!(text.contains("has no member `b`"), "{text}");
}

#[test]
fn a_comparison_other_than_equality_is_still_checked() {
    accepted(
        "S :: struct { a: s32; }\n#assert(size_of(S) <= 4);\n#assert(size_of(S) != 8);\nmain :: () { }",
    );
}

#[test]
fn a_size_compared_with_a_constant_is_still_checked() {
    accepted("W :: 4;\nS :: struct { a: s32; }\n#assert(size_of(S) == W);\nmain :: () { }");
    assert_eq!(
        headline("W :: 8;\nS :: struct { a: s32; }\n#assert(size_of(S) == W);\nmain :: () { }"),
        "error[static-assert]: #assert failed: `(size_of(S) == W)` is false",
    );
}

#[test]
fn a_struct_that_contains_itself_is_reported_by_a_size_assert() {
    let text = compile("Cyc :: struct { a: Cyc; }\n#assert(size_of(Cyc) == 4);\nmain :: () { }")
        .expect_err("expected an error");

    assert!(text.contains("error[struct-contains-itself-use]"), "{text}");
}

#[test]
fn an_unknown_type_in_a_size_assert_is_reported() {
    let text =
        compile("#assert(size_of(Missing) == 8);\nmain :: () { }").expect_err("expected an error");

    assert!(text.contains("unknown identifier `Missing`"), "{text}");
}
