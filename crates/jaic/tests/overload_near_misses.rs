//! A call no overload takes says how many overloads it tried and notes the nearest few, each with
//! the reason it missed. A single procedure keeps its own message.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::Diagnostic;
use test_support::compiler::compile_virtual;

fn rendered(source: &str) -> (Diagnostic, String) {
    let (compiler, result) = compile_virtual(&[("/main.jai", source)], "/main.jai", |_| {});
    let Err(d) = result else {
        panic!("expected an error in:\n{source}");
    };
    let text = compiler.render(&d);

    (*d, text)
}

fn notes(d: &Diagnostic) -> Vec<&str> {
    d.notes.iter().map(|(_, n)| n.as_str()).collect()
}

#[test]
fn a_call_names_the_overload_count_and_each_near_miss() {
    let (d, text) = rendered(
        "f :: (x: s32) {}
f :: (x: s32, y: s32) {}
f :: (x: *s64) {}
f :: (x: string) {}
main :: () { a: s64 = 1; f(a); }",
    );

    assert!(
        d.message
            .ends_with("matches these arguments among 4 overloads"),
        "{text}"
    );
    let notes = notes(&d);

    assert_eq!(notes.len(), 3, "{text}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("`s32`") && n.contains("`s64`")),
        "{text}"
    );
    assert!(notes.iter().any(|n| n.contains("`*s64`")), "{text}");
    assert!(notes.iter().any(|n| n.contains("one more than")), "{text}");
}

#[test]
fn a_pointer_level_apart_is_the_nearest_miss() {
    let (d, text) = rendered(
        "Foo :: struct { n: s64; }
g :: (x: *Foo) {}
g :: (x: s32, y: s32, z: s32) {}
main :: () { foo: Foo; g(foo); }",
    );
    let notes = notes(&d);

    assert!(
        notes[0].contains("`*Foo`") && notes[0].contains("pointer"),
        "{text}"
    );
}

#[test]
fn an_as_base_that_would_match_is_named() {
    let (d, text) = rendered(
        "Base :: struct { id: s64; }
Derived :: struct { using #as base: Base; extra: s64; }
h :: (b: *Base) {}
h :: (n: s32, m: s32) {}
main :: () { d: Derived; h(d); }",
    );

    assert!(notes(&d).iter().any(|n| n.contains("#as")), "{text}");
}

#[test]
fn at_most_three_near_misses_are_noted() {
    let overloads: String = (0..6)
        .map(|i| {
            format!(
                "k :: (x: {}) {{}}\n",
                ["s8", "s16", "s32", "s64", "u8", "u16"][i]
            )
        })
        .collect();
    let (d, text) = rendered(&format!("{overloads}main :: () {{ a: float = 1; k(a); }}"));

    assert!(d.message.ends_with("among 6 overloads"), "{text}");
    assert_eq!(d.notes.len(), 3, "{text}");
}

#[test]
fn a_named_argument_no_overload_has_is_noted() {
    let (d, text) = rendered(
        "m :: (width: s64) {}
m :: (width: s64, height: s64) {}
main :: () { m(width = 1, depth = 2); }",
    );

    assert!(d.message.ends_with("among 2 overloads"), "{text}");
    assert!(notes(&d).iter().any(|n| n.contains("`depth`")), "{text}");
}

#[test]
fn overloads_with_no_near_miss_list_the_first_three_candidates() {
    let (d, text) = rendered(
        "n :: (s: string) {}
n :: (b: bool, c: bool, e: bool) {}
main :: () { n(1.5); }",
    );

    assert!(d.message.ends_with("among 2 overloads"), "{text}");
    assert_eq!(notes(&d), ["a candidate is declared here"; 2], "{text}");

    let (d, text) = rendered(
        "n :: (s: string) {}
n :: (b: bool, c: bool, d: bool, e: bool) {}
n :: (s: string, t: string, u: string) {}
n :: (b: bool, c: bool, e: bool) {}
main :: () { n(1.5); }",
    );

    assert_eq!(d.notes.len(), 3, "{text}");
}

#[test]
fn a_single_procedure_keeps_its_message() {
    let (d, text) = rendered(
        "only :: (x: s32) {}
main :: () { only(\"no\"); }",
    );

    assert!(d.message.starts_with("in call to `only`"), "{text}");
    assert!(!text.contains("among"), "{text}");
}

#[test]
fn an_argument_every_overload_rejects_for_one_type_is_named() {
    let (d, text) = rendered(
        "check :: (ok: bool, why: string) {}
check :: (ok: bool) {}
main :: () { n := 1; check(*n); }",
    );

    assert_eq!(
        d.message,
        "in call to `check`: argument of type `*s64` does not match parameter type `bool`",
        "{text}"
    );
}

#[test]
fn overloads_that_want_another_type_there_are_all_listed() {
    let (d, text) = rendered(
        "check :: (ok: s32, why: string) {}
check :: (ok: bool) {}
main :: () { n := 1; check(*n); }",
    );

    assert!(d.message.ends_with("among 2 overloads"), "{text}");
}

#[test]
fn an_operator_names_the_count_and_the_near_misses() {
    let overloads: String = (0..6)
        .map(|i| format!("S{i} :: struct {{ n: s64; }}\noperator + :: (a: S{i}, b: S{i}) -> S{i} {{ return a; }}\n"))
        .collect();
    let (d, text) = rendered(&format!(
        "{overloads}Other :: struct {{ n: s64; }}
Wide :: struct {{ n: s64; }}
operator + :: (a: *Wide, b: s64) -> s64 {{ return b; }}
main :: () {{ a: S0; b: Other; c := a + b; w: Wide; d := w + 1; }}"
    ));

    assert!(
        d.message
            .contains("no `operator +` for `S0` and `Other` among 7 overloads"),
        "{text}"
    );
    assert!(!text.contains("more `operator +`"), "{text}");
    assert!(d.notes.len() <= 3, "{text}");
}

#[test]
fn an_operator_with_a_pointer_level_miss_says_so() {
    let (d, text) = rendered(
        "Wide :: struct { n: s64; }
Tall :: struct { n: s64; }
operator + :: (a: *Wide, b: s64) -> s64 { return b; }
operator + :: (a: Tall, b: Tall) -> Tall { return a; }
main :: () { w: Wide; c := w + 1; }",
    );

    assert!(d.message.contains("among 2 overloads"), "{text}");
    assert!(
        notes(&d)
            .iter()
            .any(|n| n.contains("`*Wide`") && n.contains("pointer")),
        "{text}"
    );
}

#[test]
fn a_for_expansion_names_the_count_and_the_pointer_level() {
    let (d, text) = rendered(
        "P :: struct { x: s64; }
Q :: struct { y: s64; }
For_Flags :: u32;
for_expansion :: (q: **P, body: Code, flags: For_Flags) #expand { #insert body; }
for_expansion :: (q: Q, body: Code, flags: For_Flags) #expand { #insert body; }
main :: () { p: P; for p { } }",
    );

    assert!(d.message.ends_with("among 2 overloads"), "{text}");
    assert!(
        notes(&d)
            .iter()
            .any(|n| n.contains("`**P`") && n.contains("pointer")),
        "{text}"
    );
}

#[test]
fn an_array_of_the_wrong_kind_is_noted() {
    let (d, text) = rendered(
        "p :: (a: *[..] $T, x: T) {}
p :: (a: s32, b: s32, c: s32) {}
main :: () { v: [] s64; p(*v, 4); }",
    );

    assert!(
        notes(&d)
            .iter()
            .any(|n| n.starts_with("array kind mismatch with")),
        "{text}"
    );
}

#[test]
fn comparing_structs_with_unrelated_overloads_in_scope_keeps_the_help() {
    for op in ["==", "!="] {
        let (_, text) = rendered(&format!(
            "Move :: struct {{ a, b: u8; }}
Other :: struct {{ n: s64; }}
operator == :: (a: Other, b: Other) -> bool {{ return a.n == b.n; }}
main :: () {{ x, y: Move; if x {op} y {{ }} }}"
        ));

        assert!(
            text.contains("compare its members, or declare `operator ==` for the struct"),
            "{op}: {text}"
        );
    }
}

const ENUMS: &str = "Cursor :: enum { ARROW; IBEAM; }
Mode :: enum { FAST; SLOW; }
Speed :: enum { SLOW; }
";

#[test]
fn a_bare_name_the_parameter_enum_lacks_is_an_unknown_identifier() {
    for declarations in [
        "take :: (c: Cursor) {}",
        "take :: (c: Cursor) {}\ntake :: (s: Speed) {}",
    ] {
        let (d, text) = rendered(&format!(
            "{ENUMS}{declarations}\nmain :: () {{ take(FAST); }}"
        ));

        assert_eq!(d.message, "unknown identifier `FAST`", "{text}");
        assert!(text.contains("`FAST` is a member of enum `Mode`"), "{text}");
    }
}

#[test]
fn a_dotted_member_the_parameter_enum_lacks_is_named() {
    for argument in [".FAST", ".ARROW | .FAST"] {
        let (d, text) = rendered(&format!(
            "{ENUMS}take :: (c: Cursor) {{}}\nmain :: () {{ take({argument}); }}"
        ));

        assert_eq!(
            d.message, "in call to `take`: enum `Cursor` has no member `FAST`",
            "{text}"
        );
        assert!(!text.contains("is not an enum"), "{text}");
    }
}
