//! A name brought in twice through `using` is reported at the second declaration of the name,
//! with notes at the other declaration and at each `using` that brought a name in.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::expect::Program;

const ALSO: &str = "`x` is also declared here";
const THROUGH: &str = "`x` comes into scope through this `using`";

#[test]
fn struct_clash_points_at_the_second_field_with_notes_on_both_usings() {
    let source = "A :: struct { x: int; }\nB :: struct { x: float; }\n\
                  C :: struct { using a: A; using b: B; }\nmain :: () {}";

    Program::new(source)
        .rejected()
        .message("the name `x` is brought in twice")
        .at("x: float")
        .notes_at(ALSO, &["x: int"])
        .notes_at(THROUGH, &["a: A", "b: B"]);
}

#[test]
fn a_clash_through_a_nested_using_points_at_the_inner_field() {
    let source = "A :: struct { x: int; }\nInner :: struct { x: float; }\n\
                  B :: struct { using i: Inner; }\n\
                  C :: struct { using a: A; using b: B; }\nmain :: () {}";

    Program::new(source)
        .rejected()
        .at("x: float")
        .notes_at(ALSO, &["x: int"]);
}

#[test]
fn a_declaration_after_a_used_variable_clashes_with_the_member() {
    let source = "Outer :: struct { x: s32; }\nmain :: () { o: Outer; using o; x := 1; }";

    Program::new(source)
        .rejected()
        .at("x := 1")
        .notes_at(ALSO, &["x: s32"])
        .notes_at(THROUGH, &["o; x"]);
}

#[test]
fn a_using_after_a_constant_clashes_at_the_member() {
    let source = "Outer :: struct { x: s32; }\nmain :: () { o: Outer; x :: 5; using o; }";

    Program::new(source)
        .rejected()
        .at("x: s32")
        .notes_at(ALSO, &["x :: 5"])
        .notes_at(THROUGH, &["o; }"]);
}
