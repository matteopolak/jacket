//! Original callable-provenance fixtures. Structural type equality is never evidence of a name match.
use test_support::lsp::{cursor, file_uri, lean_session};

fn names(source: &str) -> Vec<String> {
    let (text, at) = cursor(source);
    let mut s = lean_session();
    let uri = file_uri("/callback-arguments/main.jai");

    s.open(uri.clone(), 1, text.clone()).unwrap();
    s.completion(&uri, at)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| i.detail.starts_with("parameter "))
        .map(|i| i.label)
        .collect()
}

#[test]
fn same_shaped_callback_fields_keep_independent_headers() {
    let declarations = "Holder :: struct { callback: (public_option := false) -> int; }\nOther :: struct { callback: (private_option := true) -> int; }\nmain :: () { h: Holder; other: Other; ";

    assert_eq!(
        names(&format!("{declarations}h.callback(|); }}")),
        ["public_option"]
    );
    assert_eq!(
        names(&format!("{declarations}other.callback(|); }}")),
        ["private_option"]
    );
    assert_eq!(
        names(&format!("{declarations}h.callback(private_|); }}")),
        [] as [std::string::String; 0]
    );
}

#[test]
fn declared_callback_header_wins_over_initializer_and_same_type_alias() {
    assert_eq!(
        names(
            "implementation :: (implementation_name: bool) -> int { return 1; }\nmain :: () { value: (declared_name: bool) -> int = implementation; value(|); }"
        ),
        ["declared_name"]
    );
    assert_eq!(
        names(
            "implementation :: (implementation_name: bool) -> int { return 1; }\nmain :: () { value: (declared_name: bool) -> int = implementation; alias := value; alias(|); }"
        ),
        ["declared_name"]
    );
    assert_eq!(
        names("main :: (callback: (argument: int, option := false) -> int) { callback(1, op|); }"),
        ["option"]
    );
    assert_eq!(
        names(
            "implementation :: (implementation_name: bool) -> int { return 1; }\nmain :: () { value: (declared_name: bool) -> int = implementation; value(declared_na|me = true); }"
        ),
        ["declared_name"]
    );
}

#[test]
fn grouped_nested_and_unclosed_callback_calls_use_actual_callee() {
    let prefix = "Holder :: struct { callback: (argument: int, option := false) -> int; }\nmain :: () { h: Holder; ";

    assert_eq!(
        names(&format!("{prefix}(h.callback)(1, op|); }}")),
        ["option"]
    );
    assert_eq!(
        names(&format!("{prefix}h.callback(h.callback(1, op|")),
        ["option"]
    );
    assert_eq!(
        names(&format!("{prefix}h.callback(1, op|\n}}\nhealthy :: 1;")),
        ["option"]
    );
}

#[test]
fn callback_slots_filter_both_sides_and_positional_arguments() {
    let prefix = "main :: (callback: (first: int, second := false, third := true) -> int) { ";

    assert_eq!(
        names(&format!("{prefix}callback(1, |); }}")),
        ["second", "third"]
    );
    assert_eq!(
        names(&format!(
            "{prefix}callback(first = 1, se|, third = true); }}"
        )),
        ["second"]
    );
    assert_eq!(
        names(&format!(
            "{prefix}callback(1, second = false, third = true, |); }}"
        )),
        [] as [std::string::String; 0]
    );
}

#[test]
fn pointer_promoted_and_generic_callback_fields_use_selected_member() {
    assert_eq!(
        names(
            "Holder :: struct { callback: (selected_option := false) -> int; }\nOuter :: struct { using inner: Holder; }\nmain :: () { p: *Outer; p.callback(sel|); }"
        ),
        ["selected_option"]
    );
    assert_eq!(
        names(
            "Holder :: struct (T: Type) { callback: (value: T, selected_option := false) -> T; }\nmain :: () { h: Holder(int); h.callback(1, sel|); }"
        ),
        ["selected_option"]
    );
}

#[test]
fn factory_result_retains_checked_header_without_borrowing_a_type_match() {
    assert_eq!(
        names(
            "implementation :: (implementation_name: bool) -> int { return 1; }\nCallback :: (returned_name: bool) -> int;\nfactory :: () -> Callback { return implementation; }\nmain :: () { factory()(ret|); }"
        ),
        ["returned_name"]
    );
}

#[test]
fn erased_array_element_and_unresolved_headers_do_not_borrow_names() {
    assert_eq!(
        names(
            "Other :: struct { callback: (borrowed_name: bool) -> int; }\nmain :: () { other: Other; callbacks: [2](erased_name: bool) -> int; callbacks[0](|); }"
        ),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        names(
            "Holder :: struct { callback: (unknown_name: Missing_Type) -> int; }\nmain :: () { h: Holder; h.callback(unk|); }"
        ),
        [] as [std::string::String; 0]
    );
}

#[test]
fn variadic_callback_uses_declared_runtime_slots() {
    assert_eq!(
        names(
            "main :: (callback: (first: int, rest: ..int, enabled := false) -> int) { callback(1, 2, en|); }"
        ),
        ["enabled"]
    );
}
