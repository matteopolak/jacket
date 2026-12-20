//! Member completion after receivers no name lookup leads to.
use test_support::lsp::{cursor, file_uri, lean_session};

fn labels(source: &str) -> Vec<String> {
    let (text, at) = cursor(source);
    let mut session = lean_session();
    let uri = file_uri("/receivers/main.jai");

    session.open(uri.clone(), 1, text).unwrap();
    let list = session.completion(&uri, at).unwrap();
    list.items.into_iter().map(|i| i.label).collect()
}

const COUNTER: &str = "Counter :: struct { from: int; step: int; }\n";

#[test]
fn a_macro_parameter() {
    let labels = labels(&format!(
        "{COUNTER}peek :: (c: Counter) -> int #expand {{ return c.|from; }}\nmain :: () {{ c: Counter; x := peek(c); }}"
    ));

    assert!(labels.contains(&"step".to_string()), "{labels:?}");
}

#[test]
fn a_call_result() {
    let labels = labels(&format!(
        "{COUNTER}make :: () -> Counter {{ c: Counter; return c; }}\nmain :: () {{ x := make().|from; }}"
    ));

    assert!(labels.contains(&"step".to_string()), "{labels:?}");
}

#[test]
fn an_indexed_element() {
    let labels = labels(&format!(
        "{COUNTER}main :: () {{ list: [3] Counter; x := list[0].|from; }}"
    ));

    assert!(labels.contains(&"step".to_string()), "{labels:?}");
}

/// A local declared further down the block does not yet hide the global it shadows.
#[test]
fn a_name_shadowed_only_below_the_cursor() {
    let labels = labels(&format!(
        "{COUNTER}Other :: struct {{ a: int; b: int; }}\nc: Counter;\nmain :: () {{ x := c.|from; c: Other; y := c.a; }}"
    ));

    assert!(labels.contains(&"step".to_string()), "{labels:?}");
    assert!(!labels.contains(&"b".to_string()), "{labels:?}");
}

/// A polymorphic body is checked once per instance: the members are those of every instance, so a
/// branch only one instance takes still completes.
#[test]
fn a_parameter_of_a_polymorphic_procedure_offers_every_instance() {
    let labels = labels(
        "Pair :: struct { first: int; second: int; }\n\
         Named :: struct { label: string; }\n\
         pick :: (a: $T) {\n    #if T == Pair { x := a.|first; } else { y := a; }\n}\n\
         main :: () { p: Pair; n: Named; pick(p); pick(n); }",
    );

    assert!(labels.contains(&"second".to_string()), "{labels:?}");
}

/// Whitespace before the dot does not change what the value is.
#[test]
fn a_space_before_the_dot() {
    let labels = labels(&format!(
        "{COUNTER}main :: () {{ c: Counter; x := c .|from; y := c .from; }}"
    ));

    assert!(labels.contains(&"step".to_string()), "{labels:?}");
}

/// An inferred member (`== .A`, `case .A`) is still not a member of what comes before it.
#[test]
fn an_inferred_member_has_no_receiver() {
    let labels =
        labels("Color :: enum { red; green; }\nmain :: () { c: Color; if c == .|red { } }");

    assert!(labels.contains(&"green".to_string()), "{labels:?}");
}

fn scope_labels(source: &str) -> Vec<String> {
    let (text, at) = cursor(source);
    let session = test_support::lsp::open(&text);
    let list = session.completion(&test_support::lsp::uri(), at).unwrap();

    list.items.into_iter().map(|i| i.label).collect()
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

    let named = scope_labels(
        "add_numbers :: (a: int, b: int) -> int { return a + b; }\nmain :: () {\n    v := 1;\n    v.\n    add_|\n}\n",
    );

    assert!(named.contains(&"add_numbers".to_string()), "{named:?}");

    for body in bodies {
        let labels = scope_labels(&format!(
            "identity :: (x: int) -> int {{ return x; }}\nmain :: () {{\n{body}}}\n"
        ));

        assert!(
            labels.contains(&"identity".to_string()),
            "{body}\n{labels:?}"
        );
    }
}

/// The same line still makes a member access.
#[test]
fn members_on_the_line_of_the_dot() {
    let labels =
        labels("main :: () { c: Counter; c.|fr }\nCounter :: struct { from: int; step: int; }\n");

    assert!(labels.contains(&"from".to_string()), "{labels:?}");
}
