//! The help on a parameter used in a compile-time expression when the procedure reads as a
//! struct whose `struct` was left out, and the declarations it must stay away from: those that
//! would not be a struct with the word added.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::{Code, Diagnostic};
use jaic::source::Applicability;
use test_support::compiler::compile_source;

/// Structs whose parameters need compile-time values.
const TYPES: &str = "Bytes :: struct (count: s64) { data: [count] u8; }\n\
                     Box :: struct (T: Type) { value: T; }\n";

/// The error of `source`, with the help it is rendered with, and `source` with the help's fix
/// applied when it offers `struct`.
#[track_caller]
fn check(source: &str) -> (Diagnostic, Option<String>) {
    let source = format!("{TYPES}{source}");
    let (c, result) = compile_source(&source);
    let error = result.expect_err("expected an error");

    assert_eq!(error.code, Code::LocalNotAccessible, "{}", error.message);
    let shown = c.with_name_suggestion(&error).unwrap_or(*error);
    let fixed = shown.suggestions().first().map(|suggestion| {
        let mut text = source.clone();

        for (span, new) in suggestion.replacements() {
            text.replace_range(span.start as usize..span.end as usize, new);
        }

        text
    });

    (shown, fixed)
}

/// `declaration` is offered `struct`, and with it compiles when `used` declares a variable of the
/// type.
#[track_caller]
fn offers_struct(declaration: &str, used: &str) {
    let (_, fixed) = check(&format!("{declaration}\nmain :: () {{ }}\n"));
    let fixed = fixed.unwrap_or_else(|| panic!("no help for:\n{declaration}"));
    let fixed = format!("{fixed}variable: {used};\n");
    let (c, result) = compile_source(&fixed);

    if let Err(e) = result {
        panic!(
            "the fix left an error:\n{fixed}\n{}",
            e.render(&c.src.sources)
        );
    }
}

/// `source` gets the error with no word of a struct.
#[track_caller]
fn no_help(source: &str) {
    let (shown, fixed) = check(source);

    assert_eq!(fixed, None, "unexpected help for:\n{source}");
    assert!(shown.help.is_empty(), "{:?}", shown.help);
}

/// [`no_help`] for a declaration the program does not use.
#[track_caller]
fn no_help_for(declaration: &str) {
    no_help(&format!("{declaration}\nmain :: () {{ }}\n"));
}

#[test]
fn a_struct_without_the_word_is_offered_it() {
    // The program of https://github.com/matteopolak/jacket/issues/125.
    let pool = "Pool :: (T: Type, max_count: s64) {\n    Item :: struct {\n        user_data: T;\n        next: *Item;\n    }\n\n    free_list: *Item;\n    occupancy: Bytes(max_count);\n}";
    let (shown, _) = check(&format!("{pool}\nmain :: () {{ }}\n"));

    assert_eq!(
        shown.message,
        "cannot use local `max_count` in a compile-time expression: its value is only known at runtime"
    );
    let suggestion = &shown.suggestions()[0];

    assert_eq!(
        suggestion.title,
        "if `Pool` is meant to be a struct, write `struct` before its parameters"
    );
    assert_eq!(suggestion.action_title(), "Make `Pool` a struct");
    assert_eq!(suggestion.applicability, Applicability::MaybeIncorrect);
    offers_struct(pool, "Pool(int, 4)");
}

#[test]
fn members_a_struct_can_have_keep_the_help() {
    offers_struct("f :: (n: int) { a, b: Bytes(n); }", "f(3)");
    offers_struct("f :: (n: int) { using bytes: Bytes(n); }", "f(3)");
    offers_struct(
        "f :: (n: int) { bytes: Bytes(n); union { a: int; b: float; } }",
        "f(3)",
    );
    offers_struct(
        "f :: (n: int) { #assert n > 0; bytes: Bytes(n); N :: 2; }",
        "f(3)",
    );
    offers_struct(
        "f :: (n: int) { #if n > 3 { a: int; } else { a: Bytes(n); } bytes: Bytes(n); }",
        "f(3)",
    );
    offers_struct(
        "f :: (n: int) { bytes: Bytes(n); size :: (bytes: Bytes($N)) -> int { return bytes.count; } }",
        "f(3)",
    );
}

#[test]
fn defaults_known_while_compiling_keep_the_help() {
    offers_struct(
        "K :: 3;\nf :: (n: int) { a := n * 2 + K; b := -1.5; c: *int = null; d: int = ---; e := size_of(Bytes(n)); }",
        "f(3)",
    );
    offers_struct(
        "E :: enum { A; B; }\nV :: struct { x: int; }\nf :: (n: int) { a: E = .B; b := E.A; c := V.{n}; d := int.[1, n]; e: Bytes(n); }",
        "f(3)",
    );
}

#[test]
fn parameters_a_struct_can_have_keep_the_help() {
    offers_struct(
        "f :: (name: string, x: float, T: Type = int) { a: Bytes(name.count); b := x; c: Box(T); }",
        "f(\"abc\", 1.5)",
    );
    offers_struct("f :: (sizes: ..int) { a: Bytes(sizes.count); }", "f(1, 2)");
    offers_struct(
        "g :: (x: int) { }\nf :: (n: int, callback: (int)) { a: Bytes(n); b := callback; }",
        "f(2, g)",
    );
}

#[test]
fn a_procedure_that_runs_code_gets_no_help() {
    no_help_for("f :: (n: int) { bytes: Bytes(n); bytes.data[0] = 1; }");
    no_help_for("f :: (n: int) { bytes: Bytes(n); for 1..3 { } }");
    no_help_for("f :: (n: int) { bytes: Bytes(n); if n > 1 return; }");
    no_help_for("g :: () { }\nf :: (n: int) { bytes: Bytes(n); g(); }");
    no_help_for("g :: () -> int { return 1; }\nf :: (n: int) { a := g(); bytes: Bytes(n); }");
}

#[test]
fn a_procedure_header_a_struct_cannot_have_gets_no_help() {
    no_help_for("f :: (n: int) -> int { bytes: Bytes(n); return 1; }");
    no_help_for("f :: (n: int) -> (x: int) { bytes: Bytes(n); }");
    no_help_for("f :: (n: int) #c_call { bytes: Bytes(n); }");
    no_help_for("f :: (n: int) #deprecated \"use (g)\" { bytes: Bytes(n); }");
    no_help("f :: (n: int) #expand { bytes: Bytes(n); }\nmain :: () { x := 3; f(x); }");
    no_help_for("operator + :: (a: Bytes(2), n: int) { bytes: Bytes(n); }");
    // A pointer or a variable's fields have no value while compiling.
    no_help_for("f :: (n: int, p: *u8) { bytes: Bytes(n); }");
    no_help_for("f :: (n: int, x: Any) { bytes: Bytes(n); }");
    no_help_for("f :: (n: int, using box: Box(int)) { bytes: Bytes(n); }");
}

#[test]
fn a_local_that_is_no_parameter_gets_no_help() {
    no_help("main :: () { n := 3; bytes: Bytes(n); }");
    no_help_for("f :: (m: int) { n: int; bytes: Bytes(n); }");
}

#[test]
fn members_that_need_a_running_program_get_no_help() {
    // Each reads the address or the value of a variable, which no default can.
    no_help_for("f :: (n: int) { a: int; b := *a; bytes: Bytes(n); }");
    no_help_for("f :: (n: int) { a: int; b := a; bytes: Bytes(n); }");
    no_help_for("g := 3;\nf :: (n: int) { a := g; bytes: Bytes(n); }");
    no_help_for("f :: (n: int) { bytes: Bytes(n); g :: () { x := bytes; } }");
    // The member would be declared twice.
    no_help_for("f :: (n: int) { bytes: Bytes(n); n: int; }");
}

#[test]
fn a_procedure_used_as_one_gets_no_help() {
    let f = "f :: (n: int) { bytes: Bytes(n); }";

    no_help(&format!("{f}\nmain :: () {{ f(3); }}"));
    no_help(&format!("{f}\nmain :: () {{ if true f(3); }}"));
    no_help(&format!("{f}\nmain :: () {{ x := 1; if x == 1 f(3); }}"));
    no_help(&format!("{f}\nmain :: () {{ if false {{ }} else f(3); }}"));
    no_help(&format!("{f}\nmain :: () {{ defer f(3); }}"));
    no_help(&format!("{f}\nmain :: () {{ inline f(3); }}"));
    no_help(&format!("{f}\nmain :: () {{ p := f; p(3); }}"));
    no_help(&format!(
        "{f}\ng :: (p: (int)) {{ p(3); }}\nmain :: () {{ g(f); }}"
    ));
    no_help(&format!("{f}\ng :: f;\nmain :: () {{ g(3); }}"));
    // Not a declaration of the name `f`, or not the only one.
    no_help("main :: () { f := (n: int) { bytes: Bytes(n); }; }");
    no_help_for(&format!("{f}\nf :: (s: string) {{ }}"));
}

#[test]
fn a_use_as_a_type_keeps_the_help() {
    offers_struct(
        "f :: (n: int) { bytes: Bytes(n); }\ng :: () { #if false { a: *f(3); b: [2] f(4); using c: f(5); size_of(f(6)); } }",
        "f(3)",
    );
}
