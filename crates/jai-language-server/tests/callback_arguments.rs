//! Original callable-provenance fixtures. Structural type equality is never evidence of a name match.
use test_support::lsp::server::Setup;

fn names(source: &str) -> Vec<String> {
    let (mut server, main) = Setup::lean().open(&source.replace('|', ""));

    server
        .completion(&main, source)
        .items
        .into_iter()
        .filter(|i| i.detail.starts_with("parameter "))
        .map(|i| i.label)
        .collect()
}

/// The parameter names offered at the `|` of `source` are exactly `expected`, in order.
#[track_caller]
fn check(source: &str, expected: &[&str]) {
    assert_eq!(names(source), expected, "{source}");
}

#[test]
fn same_shaped_callback_fields_keep_independent_headers() {
    let declarations = "Holder :: struct { callback: (public_option := false) -> int; }\nOther :: struct { callback: (private_option := true) -> int; }\nmain :: () { h: Holder; other: Other; ";

    check(
        &format!("{declarations}h.callback(|); }}"),
        &["public_option"],
    );
    check(
        &format!("{declarations}other.callback(|); }}"),
        &["private_option"],
    );
    check(&format!("{declarations}h.callback(private_|); }}"), &[]);
}

#[test]
fn declared_callback_header_wins_over_initializer_and_same_type_alias() {
    check(
        "implementation :: (implementation_name: bool) -> int { return 1; }\nmain :: () { value: (declared_name: bool) -> int = implementation; value(|); }",
        &["declared_name"],
    );
    check(
        "implementation :: (implementation_name: bool) -> int { return 1; }\nmain :: () { value: (declared_name: bool) -> int = implementation; alias := value; alias(|); }",
        &["declared_name"],
    );
    check(
        "main :: (callback: (argument: int, option := false) -> int) { callback(1, op|); }",
        &["option"],
    );
    check(
        "implementation :: (implementation_name: bool) -> int { return 1; }\nmain :: () { value: (declared_name: bool) -> int = implementation; value(declared_na|me = true); }",
        &["declared_name"],
    );
}

#[test]
fn grouped_nested_and_unclosed_callback_calls_use_actual_callee() {
    let prefix = "Holder :: struct { callback: (argument: int, option := false) -> int; }\nmain :: () { h: Holder; ";

    check(&format!("{prefix}(h.callback)(1, op|); }}"), &["option"]);
    check(
        &format!("{prefix}h.callback(h.callback(1, op|"),
        &["option"],
    );
    check(
        &format!("{prefix}h.callback(1, op|\n}}\nhealthy :: 1;"),
        &["option"],
    );
}

#[test]
fn callback_slots_filter_both_sides_and_positional_arguments() {
    let prefix = "main :: (callback: (first: int, second := false, third := true) -> int) { ";

    check(&format!("{prefix}callback(1, |); }}"), &["second", "third"]);
    check(
        &format!("{prefix}callback(first = 1, se|, third = true); }}"),
        &["second"],
    );
    check(
        &format!("{prefix}callback(1, second = false, third = true, |); }}"),
        &[],
    );
}

#[test]
fn pointer_promoted_and_generic_callback_fields_use_selected_member() {
    check(
        "Holder :: struct { callback: (selected_option := false) -> int; }\nOuter :: struct { using inner: Holder; }\nmain :: () { p: *Outer; p.callback(sel|); }",
        &["selected_option"],
    );
    check(
        "Holder :: struct (T: Type) { callback: (value: T, selected_option := false) -> T; }\nmain :: () { h: Holder(int); h.callback(1, sel|); }",
        &["selected_option"],
    );
}

#[test]
fn factory_result_retains_checked_header_without_borrowing_a_type_match() {
    check(
        "implementation :: (implementation_name: bool) -> int { return 1; }\nCallback :: (returned_name: bool) -> int;\nfactory :: () -> Callback { return implementation; }\nmain :: () { factory()(ret|); }",
        &["returned_name"],
    );
}

#[test]
fn erased_array_element_and_unresolved_headers_do_not_borrow_names() {
    check(
        "Other :: struct { callback: (borrowed_name: bool) -> int; }\nmain :: () { other: Other; callbacks: [2](erased_name: bool) -> int; callbacks[0](|); }",
        &[],
    );
    check(
        "Holder :: struct { callback: (unknown_name: Missing_Type) -> int; }\nmain :: () { h: Holder; h.callback(unk|); }",
        &[],
    );
}

#[test]
fn variadic_callback_uses_declared_runtime_slots() {
    check(
        "main :: (callback: (first: int, rest: ..int, enabled := false) -> int) { callback(1, 2, en|); }",
        &["enabled"],
    );
}
