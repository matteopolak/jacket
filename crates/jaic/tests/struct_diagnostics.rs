//! The messages of struct, enum and `using` diagnostics, as rendered: headline, snippet, notes and
//! help. Each case is a short program that triggers one code.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// The rendered error of `source`.
fn rendered(source: &str) -> String {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    match compiler.compile_sources(&[ProgramSource::String(source.into())]) {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => error.render(&compiler.src.sources).replace('\\', "/"),
    }
}

/// Snapshot the message `source` gives, which must carry `code`.
fn check(code: &str, source: &str) {
    check_named(code, code, source);
}

/// `check`, with the snapshot kept under `name`.
fn check_named(name: &str, code: &str, source: &str) {
    let text = rendered(source);

    assert!(text.contains(&format!("error[{code}]")), "{text}");
    assert!(!text.contains("__"), "internal names in:\n{text}");
    test_support::assert_snapshot!(name, text);
}

macro_rules! cases {
    ($($name:ident: $code:literal, $source:expr;)*) => {
        $(
            #[test]
            fn $name() {
                check($code, $source);
            }
        )*
    };
}

cases! {
    struct_behind_using_pointer: "struct-behind-using-pointer", r"In :: struct { z: int; }
S :: struct { using p: *In; #overlay(z) q: int; }
main :: () { }";
    struct_cannot_infer_element: "struct-cannot-infer-element", r"main :: () { x := .[]; }";
    struct_cannot_use_literal: "struct-cannot-use-literal", r"main :: () { s := int.{ 1 }; }";
    struct_cycle_field_layout: "struct-cycle-field-layout", r"S :: struct { a: int; #overlay(c) b: int; #overlay(b) c: int; }
main :: () { }";
    struct_cycle_field_types: "struct-cycle-field-types", r"S :: struct { a := T.b; }
T :: struct { b := S.a; }
main :: () { s: S; }";
    struct_field_target: "struct-field-target", r"S :: struct { a: [3] int; }
main :: () { s := S.{ a.count = 1 }; }";
    struct_fixed_array: "struct-fixed-array", r"main :: () { a: [3] int; x := a.size; }";
    struct_missing_argument_parameter: "struct-missing-argument-parameter", r"P :: struct($T: Type, $N: int) { a: T; }
main :: () { p: P(int); }";
    struct_no_field_named: "struct-no-field-named", r"S :: struct { a: int; #overlay(zz) b: int; }
main :: () { }";
    struct_no_parameter: "struct-no-parameter", r"P :: struct($T: Type) { a: T; }
main :: () { p: P(T = int, U = 5); }";
    struct_not_member: "struct-not-member", r"S :: struct { a: int; }
T :: struct { using s: S; zz = 5; }
main :: () { }";
    struct_only_code_expression: "struct-only-code-expression", r"main :: () { c :: #code x := 1; t := c.type; }";
    struct_overlay_needs_field: "struct-overlay-needs-field", r"S :: struct { a: int; #overlay(5) b: int; }
main :: () { }";
    struct_overlay_needs_following: "struct-overlay-needs-following", r"S :: struct { a: int; #overlay(a) }
main :: () { }";
    struct_too_many_arguments: "struct-too-many-arguments", r"P :: struct($T: Type) { a: T; }
main :: () { p: P(int, float); }";
    struct_too_many_values: "struct-too-many-values", r"S :: struct { a: int; }
main :: () { s := S.{ 1, 2 }; }";
    struct_type_no_constant: "struct-type-no-constant", r"S :: struct { a: int; }
main :: () { x := S.nothing; }";
    struct_unexpected_expression_body: "struct-unexpected-expression-body", r"S :: struct { a: int; 5; }
main :: () { }";
    enum_body_invalid: "enum-body-invalid", r"E :: enum { A; using int; }
main :: () { }";
    enum_declaration_order: "enum-declaration-order", r"E :: enum { A; #if E.B == 1 { C; } B; }
main :: () { }";
    enum_value: "enum-value", r#"E :: enum { A = "x"; }
main :: () { }"#;
    using_filter_invalid: "using-filter-invalid", r"S :: struct { a: int; }
rename :: 5;
T :: struct { using,map(rename) s: S; }
main :: () { t: T; t.a = 2; }";
}

#[test]
fn using_filter_names_not_strings() {
    check_named(
        "using_filter_names_not_strings",
        "using-filter-invalid",
        r"S :: struct { a: int; }
T :: struct { using,only .[1, 2] s: S; }
main :: () { t: T; t.a = 1; }",
    );
}

#[test]
fn using_filter_not_an_array() {
    check_named(
        "using_filter_not_an_array",
        "using-filter-invalid",
        r"S :: struct { a: int; }
names :: 5;
T :: struct { using,except names s: S; }
main :: () { t: T; t.a = 1; }",
    );
}

#[test]
fn using_filter_mapper_arity() {
    check_named(
        "using_filter_mapper_arity",
        "using-filter-invalid",
        r"S :: struct { a: int; }
rename :: (first: int, second: int) { }
T :: struct { using,map(rename) s: S; }
main :: () { t: T; t.a = 1; }",
    );
}
