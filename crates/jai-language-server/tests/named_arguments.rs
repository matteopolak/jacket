//! Original callable fixtures: parameter names come from compiler metadata, not library text.
use test_support::lsp::server::{Change, Item, Setup};

fn complete(source: &str) -> Vec<Item> {
    let (mut server, main) = Setup::lean().open(&source.replace('|', ""));

    server.completion(&main, source).items
}

/// The parameter names offered at the `|` of `source` are exactly `expected`, in order.
#[track_caller]
fn check(source: &str, expected: &[&str]) {
    assert_eq!(names(source), expected, "{source}");
}

#[test]
fn variadic_spread_defaults_and_generic_headers_use_actual_slots() {
    let decl = "f :: (first: int, rest: ..int, enabled := false) {}\nmain :: () { ";

    check(&format!("{decl}f(1, 2, 3, |); }}"), &["enabled"]);
    check(&format!("{decl}f(1, ..values, |); }}"), &["enabled"]);
    check(
        "f :: (value: $T, enabled := false) {}\nmain :: () { f(1, en|); }",
        &["enabled"],
    );
    check(
        "Holder :: struct { callback: (option: bool) -> int; }\nmain :: () { holder: Holder; holder.callback(op|); }",
        &["option"],
    );
}

#[test]
fn resolved_overload_wins_and_member_completion_is_preserved() {
    check(
        "f :: (value: int, shared := false, integer_only := false) {}\nf :: (value: string, shared := false, string_only := false) {}\nmain :: () { f(1, |shared = true); }",
        &["integer_only", "shared"],
    );
    check(
        "f :: (value: int, shared := false, integer_only := false) {}\nf :: (value: string, shared := false, string_only := false) {}\nmain :: () { f(1, sh|ared = true); }",
        &["shared"],
    );
    let items = complete(
        "Record :: struct { field: int; }\nf :: (option := false) {}\nmain :: () { r: Record; f(r.fi|); }",
    );

    assert!(items.iter().any(|i| i.label == "field"), "{items:#?}");
    assert!(
        !items.iter().any(|i| i.detail.starts_with("parameter ")),
        "{items:#?}"
    );
}

#[test]
fn known_argument_types_filter_unselected_overloads() {
    check(
        "f :: (byte: u8, enabled := false) {}\nmain :: () { f(\"x\", en|); }",
        &["enabled"],
    );
    check(
        "Record :: struct { value: int; }\nf :: (record: Record, enabled := false) {}\nmain :: () { r: Record; f(*r, en|); }",
        &["enabled"],
    );
    check(
        "f :: (code: Code, enabled := false) #expand {}\nmain :: () { f(1, en|); }",
        &["enabled"],
    );
    let declarations = "f :: (value: int, option_integer := false) {}\nf :: (value: string, option_string := false) {}\nmain :: () { ";

    check(
        &format!("{declarations}f(1, opt|); }}"),
        &["option_integer"],
    );
    check(
        &format!("{declarations}f(\"text\", opt|); }}"),
        &["option_string"],
    );
    check(
        "f :: (option: Missing_Type) {}\nmain :: () { f(op|); }",
        &[],
    );
}

#[test]
fn independent_callback_signatures_do_not_leak_other_parameter_names() {
    // The selected declaration's header wins even when a later field has an equal type.
    check(
        "Holder :: struct { callback: (public_option := false) -> int; }\nOther :: struct { callback: (private_option := false) -> int; }\nmain :: () { h: Holder; other: Other; h.callback(|); }",
        &["public_option"],
    );
}

#[test]
fn utf16_incremental_edits_recompute_the_callee_without_stale_names() {
    let text = "f :: (first := false) {}\ng :: (other := false) {}\nmain :: () { unicode := \"😀\"; f( ); }";
    let (mut server, mut main) = Setup::lean().open(text);
    let mut check = |main: &mut _, change: Option<Change>, cursor: &str, expected: &str| {
        if let Some(change) = change {
            server.change(main, &[change]);
        }

        let names: Vec<String> = server
            .completion(main, cursor)
            .items
            .into_iter()
            .filter(|i| i.detail.starts_with("parameter "))
            .map(|i| i.label)
            .collect();

        assert_eq!(names, [expected], "at {cursor:?} of:\n{}", main.text());
    };
    let to = |marked, new| {
        Some(Change {
            marked,
            new,
        })
    };

    check(&mut main, None, "f(| )", "first");
    check(&mut main, to("|f|( )", "g"), "g(| )", "other");
    check(&mut main, to("|g|( )", "f"), "f(| )", "first");
}

fn names(source: &str) -> Vec<String> {
    complete(source)
        .into_iter()
        .filter(|i| i.detail.starts_with("parameter "))
        .map(|i| i.label)
        .collect()
}

#[test]
fn incomplete_call_offers_remaining_defaults_and_preserves_expressions() {
    let collisions =
        complete("f :: (enabled := false) {}\nmain :: () { enabled := true; f(en|); }");

    assert_eq!(
        collisions.iter().filter(|i| i.label == "enabled").count(),
        2,
        "{collisions:#?}"
    );
    assert_eq!(
        collisions
            .iter()
            .filter(|i| i.label == "enabled" && i.detail.starts_with("parameter "))
            .count(),
        1,
        "{collisions:#?}"
    );
    let items = complete(
        "emit :: (message: string, enabled := false) {}\nmain :: () { enabled_local := true; emit(\"x\", en|\n}",
    );
    let enabled = items
        .iter()
        .find(|i| i.label == "enabled")
        .expect("named parameter");

    assert_eq!(enabled.insert.as_deref(), Some("enabled = "), "{items:#?}");
    assert!(
        items.iter().any(|i| i.label == "enabled_local"),
        "{items:#?}"
    );
}

#[test]
fn supplied_arguments_filter_each_overload_and_parameters_after_cursor() {
    let decl = "f :: (first: int, second := 2, third := 3) {}\n";

    check(
        &format!("{decl}main :: () {{ f(1, |); }}"),
        &["second", "third"],
    );
    check(
        &format!("{decl}main :: () {{ f(|, second = 2); }}"),
        &["first", "third"],
    );
    check(
        &format!("{decl}main :: () {{ f(second = 2, 3, |); }}"),
        &["first"],
    );
    check(&format!("{decl}main :: () {{ f(unknown = 1, |); }}"), &[]);
    let overloads = "f :: (first: int, integer_option := false) {}\nf :: (first: string, text_option := false) {}\nmain :: () { f(|); }";

    check(overloads, &["first", "integer_option", "text_option"]);
}

#[test]
fn nested_calls_methods_aliases_and_selected_callback_fields() {
    let source = "Tools :: struct { emit :: (amount: int, enabled := false) {} }\nalias :: Tools.emit;\nHolder :: struct { callback: (value: int, option := false) -> int; }\nmain :: () { holder: Holder; ";

    for call in ["Tools.emit(en|)", "alias(en|)"] {
        check(&format!("{source}{call}; }}"), &["enabled"]);
    }

    check(&format!("{source}holder.callback(op|); }}"), &["option"]);
    check(
        "f :: (outer: int) {}\ng :: (inner: int) -> int { return inner; }\nmain :: () { f(g(in|)); }",
        &["inner"],
    );
}

#[test]
fn nested_incomplete_calls_resolve_from_the_original_scope() {
    check(
        "outer :: (value: int) {}\nTools :: struct { emit :: (enabled := false) -> int { return 1; } }\nmain :: () { outer(Tools.emit(en|\n}",
        &["enabled"],
    );
    check(
        "emit :: (text: string, enabled := false) {}\nmain :: () {\n    emit(\"x\", en|\n    healthy := 42;\n}",
        &["enabled"],
    );
    assert!(names("emit :: (wrong_option := false) -> int { return 1; }\nHolder :: struct { emit: (own_option := false) -> int; }\nmain :: () { h: Holder; (h).emit(wr|\n}").is_empty(),"a complex receiver must never be truncated to an unrelated global name");
    check(
        "outer :: (value: int) {}\ninner :: (inner_option := false) -> int { return 1; }\nmain :: () { outer(inner(in|\n}",
        &["inner_option"],
    );
    check(
        "Tools :: struct { emit :: (enabled := false) -> int { return 1; } }\nmain :: () { Tools.emit(en|\n}",
        &["enabled"],
    );
}

#[test]
fn values_members_comments_strings_and_unresolved_callees_do_not_invent_names() {
    let decl = "f :: (first: string, enabled := false) {}\nmain :: () { ";

    for call in [
        "f(first = en|)",
        "f(\"en|\")",
        "f(/* en| */)",
        "f(thing.en|)",
        "missing(en|)",
        "f((en|))",
        "f(1,, en|)",
    ] {
        assert!(names(&format!("{decl}{call}; }}")).is_empty(), "{call}");
    }

    check(
        &format!("{decl}f(\"comma, )\", /* comma, ( */ en|); }}"),
        &["enabled"],
    );
}

#[test]
fn insertion_replaces_whole_utf16_word_and_preserves_or_normalizes_separator() {
    for (tail, expected) in [
        ("en|abled", "enabled = "),
        ("en|abled = true", "enabled"),
        ("en|abled: true", "enabled = "),
        ("en|abled:= true", "enabled = "),
    ] {
        let source =
            format!("f :: (enabled := false) {{}}\nmain :: () {{ s := \"😀\"; f({tail}); }}");
        let item = complete(&source)
            .into_iter()
            .find(|i| i.label == "enabled")
            .unwrap();

        // `insert` is only there when it isn't the label.
        assert_eq!(
            item.insert.as_deref().unwrap_or(&item.label),
            expected,
            "{source}"
        );
        let text = source.replace('|', "");
        let (_server, main) = Setup::lean().open(&text);

        assert_eq!(
            item.replace.unwrap().start,
            main.position("f(|en"),
            "{source}"
        );
    }
}

#[test]
fn named_arguments_rank_before_locals_and_file_names() {
    let items = complete(
        "emit :: (format: string, args: ..int, to_standard_error := false) {}\n__hidden :: 1;\nmain :: () {\n    local := 1;\n    emit(\"x\", 1, |);\n}",
    );
    let sort = |label: &str| {
        let item = items
            .iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("{label} offered"));
        item.sort_text.clone().unwrap_or_else(|| item.label.clone())
    };

    assert!(sort("to_standard_error") < sort("local"), "{items:#?}");
    assert!(sort("local") < sort("main"), "{items:#?}");
    // The first character says whether the name fits the expected type, the second its rank.
    let rank = |label: &str| sort(label).chars().nth(1);

    assert!(
        rank("local") == Some('1') && rank("main") == Some('2'),
        "{items:#?}"
    );
    // A `__` name declared in this file is the user's own and ranks with the file's other names.
    assert_eq!(rank("__hidden"), rank("main"), "{items:#?}");
}

#[test]
fn a_procedure_alias_offers_the_aliased_procedures_parameters() {
    let decl = "Impl :: struct { f :: (a: int, rest: ..int, flag := false) {} }\ng :: Impl.f;\nh :: g;\nmain :: () { ";

    check(&format!("{decl}g(1, 2, |); }}"), &["flag"]);
    check(&format!("{decl}h(1, 2, |); }}"), &["flag"]);
    let any = "f :: (format: string, args: ..Any, flag := false) {}\nmain :: () { ";

    check(&format!("{any}f(\"%\\n\", 1, |); }}"), &["flag"]);
    check(
        "f :: (format: string, args: ..Any, flag := false) {}\nmain :: () {\n    count := 3;\n    f(\"%\\n\", 1, |);\n}\n",
        &["flag"],
    );
}

#[test]
fn overloaded_callees_mark_which_overload_declares_a_parameter() {
    let items = complete(
        "f :: (value: int, integer_only := false) {}\nf :: (value: string, string_only := false) {}\nmain :: () { f(|); }",
    );
    let detail = |name: &str| {
        items
            .iter()
            .find(|i| i.label == name && i.detail.starts_with("parameter "))
            .unwrap_or_else(|| panic!("{name} missing"))
            .detail
            .clone()
    };

    assert!(
        detail("integer_only").ends_with("(overload 1)"),
        "{items:#?}"
    );
    assert!(
        detail("string_only").ends_with("(overload 2)"),
        "{items:#?}"
    );
    assert!(detail("value").ends_with("(overloads 1, 2)"), "{items:#?}");
}
