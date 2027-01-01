//! Independent compiler-owner reductions, checkpoint 36ea131e; strict authored source locations.
use jai_language_server::Position;
use test_support::lsp::server::{Change, Doc, Server, Setup};

/// For each of `targets`, a cursor and the cursor of its declaration: the cursor has a hover and
/// goes to that declaration alone, before, during and after an unfinished line is at the end.
fn check(source: &str, targets: &[(&str, &str)]) {
    const SUFFIX: &str = "\n// 😀 UTF-16 edit\nunrelated :: (";

    let (mut server, mut main) = Setup::lean().open(source);
    // The positions in `source`: the edits are all after it.
    let targets: Vec<_> = targets
        .iter()
        .map(|&(usage, declaration)| (usage, main.position(usage), main.position(declaration)))
        .collect();
    let append = format!("{source}|");
    let remove = format!("{source}|{SUFFIX}|");

    for version in 1..=3 {
        if version > 1 {
            let (marked, new) = if version == 2 {
                (append.as_str(), SUFFIX)
            } else {
                (remove.as_str(), "")
            };

            server.change(
                &mut main,
                &[Change {
                    marked,
                    new,
                }],
            );
        }

        check_version(&mut server, &main, source, version, &targets);
    }
}

fn check_version(
    server: &mut Server,
    main: &Doc,
    source: &str,
    version: i32,
    targets: &[(&str, Position, Position)],
) {
    let text = main.text();
    let errors: Vec<_> = server
        .diagnostics(main)
        .into_iter()
        .filter(|d| d.severity == 1)
        .collect();

    if version == 2 {
        assert!(
            !errors.is_empty(),
            "the incomplete suffix must remain an error:\n{text}"
        );
    } else {
        assert!(errors.is_empty(), "{text}\n{errors:?}");
    }

    assert!(
        errors
            .iter()
            .all(|d| d.range.start.line >= source.lines().count() as u32),
        "{text}\n{errors:?}"
    );

    for &(usage, position, target) in targets {
        assert!(
            server.try_hover(main, position).is_some(),
            "hover at {usage:?}, version {version}:\n{text}"
        );
        let definitions = server.definition(main, position);

        assert_eq!(
            definitions.len(),
            1,
            "{usage:?}, version {version}: {definitions:?}\n{text}"
        );
        assert_eq!(definitions[0].uri, main.uri(), "{usage:?}\n{text}");
        assert_eq!(
            definitions[0].range.start, target,
            "{usage:?}, version {version}:\n{text}"
        );
    }
}

#[test]
fn dependent_and_baked_struct_arguments_use_selected_parameter_declarations() {
    check(
        "Container :: struct (T: Type, callback: (value: T) -> T) { item: T; }\nidentity :: (actual: s64) -> s64 { return actual; }\nFixed :: #bake_arguments Container(T = s64);\nAlias :: Fixed;\nfirst: Container(T = s64, callback = identity);\nsecond: Alias(callback = identity);\nmain :: () {}\n",
        &[
            ("callback = identity);\nsecond", "callback:"),
            ("callback = identity);\nmain", "callback:"),
        ],
    );
}

#[test]
fn nested_and_zero_overrides_keep_each_selected_member_source() {
    check(
        "Base :: struct { value: s64; }\nMiddle :: struct { using #as base: Base; }\nDerived :: struct {\nusing #as middle: Middle;\nmiddle.base.value = 0;\n}\nPromoted :: struct { using #as parent: Base; value = 1; }\nmain :: () { a: Derived; b: Promoted; }\n",
        &[
            ("middle.base", "middle: Middle"),
            ("base.value", "base: Base"),
            ("value = 0", "value: s64"),
            ("value = 1", "value: s64"),
        ],
    );
}

#[test]
fn structural_parameter_types_do_not_merge_authored_names() {
    check(
        "First :: #type (left: s64) -> (answer: s64);\nSecond :: #type (right: s64) -> (result: s64);\nmain :: () { first: First; second: Second; }\n",
        &[
            ("left:", "left:"),
            ("right:", "right:"),
            ("answer:", "answer:"),
            ("result:", "result:"),
        ],
    );
}

#[test]
fn procedure_type_parameters() {
    check(
        r"Callback :: #type (left: s64, right: s64) -> s64;
Record :: struct { callback: #type (item: s64) -> s64; }
main :: () { record: Record; callback: Callback; }
",
        &[("left:", "left:"), ("right:", "right:"), ("item:", "item:")],
    );
}

#[test]
fn named_generic_callback() {
    check(
        r"Box :: struct (callback: (value: s64) -> s64) { value: s64; }
identity :: (actual: s64) -> s64 { return actual; }
box: Box(callback = identity);
main :: () {}
",
        &[("callback = identity", "callback:")],
    );
}

#[test]
fn inherited_member_default() {
    check(
        r"Base :: struct { value: s64; }
Derived :: struct {
    using #as base: Base;
    base.value = 7;
}
main :: () { record: Derived; result := record.value; }
",
        &[("value = 7", "value: s64"), ("value; }\n", "value: s64")],
    );
}
