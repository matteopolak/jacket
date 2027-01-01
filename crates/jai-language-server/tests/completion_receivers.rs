//! Member completion after receivers no name lookup leads to.
use test_support::lsp::server::{Completion, Setup};

fn completion(source: &str) -> Completion {
    let (mut server, main) = Setup::lean().open(&source.replace('|', ""));

    server.completion(&main, source)
}

const COUNTER: &str = "Counter :: struct { from: int; step: int; }\n";

#[test]
fn a_macro_parameter() {
    completion(&format!(
        "{COUNTER}peek :: (c: Counter) -> int #expand {{ return c.|from; }}\nmain :: () {{ c: Counter; x := peek(c); }}"
    )).check(&["step"], &[]);
}

#[test]
fn a_call_result() {
    completion(&format!(
        "{COUNTER}make :: () -> Counter {{ c: Counter; return c; }}\nmain :: () {{ x := make().|from; }}"
    )).check(&["step"], &[]);
}

#[test]
fn an_indexed_element() {
    completion(&format!(
        "{COUNTER}main :: () {{ list: [3] Counter; x := list[0].|from; }}"
    ))
    .check(&["step"], &[]);
}

/// A local declared further down the block does not yet hide the global it shadows.
#[test]
fn a_name_shadowed_only_below_the_cursor() {
    completion(&format!(
        "{COUNTER}Other :: struct {{ a: int; b: int; }}\nc: Counter;\nmain :: () {{ x := c.|from; c: Other; y := c.a; }}"
    )).check(&["step"], &["b"]);
}

/// A polymorphic body is checked once per instance: the members are those of every instance, so a
/// branch only one instance takes still completes.
#[test]
fn a_parameter_of_a_polymorphic_procedure_offers_every_instance() {
    completion(
        "Pair :: struct { first: int; second: int; }\n\
         Named :: struct { label: string; }\n\
         pick :: (a: $T) {\n    #if T == Pair { x := a.|first; } else { y := a; }\n}\n\
         main :: () { p: Pair; n: Named; pick(p); pick(n); }",
    )
    .check(&["second"], &[]);
}

/// Whitespace before the dot does not change what the value is.
#[test]
fn a_space_before_the_dot() {
    completion(&format!(
        "{COUNTER}main :: () {{ c: Counter; x := c .|from; y := c .from; }}"
    ))
    .check(&["step"], &[]);
}

/// An inferred member (`== .A`, `case .A`) is still not a member of what comes before it.
#[test]
fn an_inferred_member_has_no_receiver() {
    completion("Color :: enum { red; green; }\nmain :: () { c: Color; if c == .|red { } }")
        .check(&["green"], &[]);
}

fn scope_completion(source: &str) -> Completion {
    let (mut server, main) = Setup::stdlib().open(&source.replace('|', ""));

    server.completion(&main, source)
}

/// A `v.` that ends its line starts no member access for the name on the next line: the name
/// is a statement of its own, so the names in scope are offered.
#[test]
fn names_after_an_unfinished_member_access() {
    let bodies = [
        "    v := 1;\n    v.\n    ide|\n",
        "    v := 1;\n    v.\n    w := 2;\n    ide|\n",
        "    identity :: (x: int) -> int { return x; }\n    v := 1;\n    v.\n    ide|\n",
        "    v := 1;\n    v.\n    if v { w := 2; }\n    identity :: (x: int) -> int { return x; }\n    ide|\n",
    ];

    scope_completion(
        "add_numbers :: (a: int, b: int) -> int { return a + b; }\nmain :: () {\n    v := 1;\n    v.\n    add_|\n}\n",
    ).check(&["add_numbers"], &[]);

    for body in bodies {
        scope_completion(&format!(
            "identity :: (x: int) -> int {{ return x; }}\nmain :: () {{\n{body}}}\n"
        ))
        .check(&["identity"], &[]);
    }
}

/// The same line still makes a member access.
#[test]
fn members_on_the_line_of_the_dot() {
    completion("main :: () { c: Counter; c.|fr }\nCounter :: struct { from: int; step: int; }\n")
        .check(&["from"], &[]);
}
