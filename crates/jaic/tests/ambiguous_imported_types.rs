//! A name that two imported modules declare as different types is ambiguous where it is used,
//! while two names for one type are not.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use test_support::compiler::compile_virtual;

fn outcome(modules: &[(&str, &str)], main: &str) -> Result<(), String> {
    let mut files: Vec<(&str, &str)> = modules.to_vec();

    files.push(("/main.jai", main));

    let (_, result) = compile_virtual(&files, "/main.jai", |options| {
        options.import_paths = vec!["/lib".into()];
    });

    result.map_err(|d| d.message.clone())
}

const ONE: (&str, &str) = ("/lib/One/module.jai", "Color :: struct { r: u8; }");
const TWO: (&str, &str) = ("/lib/Two/module.jai", "Color :: struct { g: u8; }");

#[test]
fn two_different_types_with_one_name_are_ambiguous_at_the_use() {
    let message = outcome(
        &[ONE, TWO],
        "#import \"One\"; #import \"Two\";\nmain :: () { c: Color; }",
    )
    .expect_err("ambiguous");

    assert!(message.contains("ambiguous"), "{message}");
    assert!(message.contains("Color"), "{message}");
}

#[test]
fn the_ambiguity_is_reported_for_a_value_use_too() {
    let message = outcome(
        &[ONE, TWO],
        "#import \"One\"; #import \"Two\";\nmain :: () { c := Color.{}; }",
    )
    .expect_err("ambiguous");

    assert!(message.contains("ambiguous"), "{message}");
}

#[test]
fn a_name_that_is_never_used_is_not_ambiguous() {
    outcome(
        &[ONE, TWO],
        "#import \"One\"; #import \"Two\";\nmain :: () { }",
    )
    .unwrap();
}

#[test]
fn naming_the_module_says_which_type_is_meant() {
    outcome(
        &[ONE, TWO],
        "A :: #import \"One\"; B :: #import \"Two\";\nmain :: () { a: A.Color; b: B.Color; }",
    )
    .unwrap();
}

#[test]
fn a_name_the_program_declares_beats_the_imported_ones() {
    outcome(
        &[ONE, TWO],
        "#import \"One\"; #import \"Two\";\nColor :: struct { b: u8; }\nmain :: () { c: Color; }",
    )
    .unwrap();
}

#[test]
fn two_names_for_one_type_are_accepted() {
    let alias = (
        "/lib/Alias/module.jai",
        "One :: #import \"One\"; Color :: One.Color;",
    );

    outcome(
        &[ONE, alias],
        "#import \"One\"; #import \"Alias\";\nmain :: () { c: Color; c.r = 1; }",
    )
    .unwrap();
}

#[test]
fn the_same_type_reached_through_two_imports_is_accepted() {
    let reexport = (
        "/lib/Reexport/module.jai",
        "#import \"One\"; using One :: #import \"One\";",
    );

    outcome(
        &[ONE, reexport],
        "#import \"One\"; #import \"Reexport\";\nmain :: () { c: Color; c.r = 1; }",
    )
    .unwrap();
}

#[test]
fn two_names_for_one_constant_are_accepted() {
    let one = ("/lib/Scalars/module.jai", "TAU :: cast(float32) 6.5;");
    let alias = (
        "/lib/Alias/module.jai",
        "Scalars :: #import \"Scalars\"; TAU :: Scalars.TAU;",
    );

    outcome(
        &[one, alias],
        "#import \"Scalars\"; #import \"Alias\";\nmain :: () { #assert(TAU == 6.5); }",
    )
    .unwrap();
}

#[test]
fn two_constants_with_one_name_and_different_values_are_ambiguous() {
    let one = ("/lib/Scalars/module.jai", "SIZE :: 4;");
    let other = ("/lib/Other/module.jai", "SIZE :: 8;");
    let message = outcome(
        &[one, other],
        "#import \"Scalars\"; #import \"Other\";\nmain :: () { x := SIZE; }",
    )
    .expect_err("ambiguous");

    assert!(message.contains("ambiguous"), "{message}");
}

#[test]
fn two_names_for_one_module_are_accepted() {
    let first = (
        "/lib/First/module.jai",
        "Shared :: #import \"One\"; make_first :: () {}",
    );
    let second = (
        "/lib/Second/module.jai",
        "Shared :: #import \"One\"; make_second :: () {}",
    );

    outcome(
        &[ONE, first, second],
        "#import \"First\"; #import \"Second\";\nmain :: () { c: Shared.Color; c.r = 1; }",
    )
    .unwrap();
}
