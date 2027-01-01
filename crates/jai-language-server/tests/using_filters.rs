//! Filtered imports keep their alias and explain contextual using modifiers.
use serde_json::json;
use test_support::lsp::server::{Expect::*, Setup};
use test_support::lsp::{at, position};

const DOG: &str = "foo :: 1;\nbar :: 2;\nbaz :: 3;\nkept :: 4;\n";

#[test]
fn named_except_import_preserves_qualified_access_and_selector_navigation() {
    let text = "using,except(foo, bar, baz) Dog :: #import \"Dog\";\nmain :: () { result := kept + Dog.foo + Dog.bar + Dog.baz; }\n";
    let (mut server, main) = Setup::virtual_modules(&[("modules/Dog/module.jai", DOG)]).open(text);
    let found = server.diagnostics(&main);

    assert!(found.iter().all(|d| d.severity != 1), "{text}{found:?}");
    let list = server.completion(&main, "| result");

    list.check(&["kept", "Dog"], &["foo", "bar", "baz"]);

    for (name, marker, declaration) in [
        ("foo", "foo,", "foo ::"),
        ("bar", "bar,", "bar ::"),
        ("baz", "baz)", "baz ::"),
    ] {
        server.hover(&main, marker).check(&[Has(name)]);
        let targets = server.definition(&main, marker);

        assert_eq!(targets.len(), 1, "{marker}: {targets:?}\n{text}");
        assert_eq!(
            targets[0].uri,
            server.uri("modules/Dog/module.jai"),
            "{marker}\n{text}"
        );
        assert_eq!(
            targets[0].range.start,
            at(DOG, declaration),
            "{marker}\n{text}"
        );
    }
}

#[test]
fn using_filter_modifiers_have_contextual_hover_without_semantic_analysis() {
    for (name, suffix, description) in [
        ("only", "(foo) value;", "selected names"),
        (
            "except",
            "(foo, bar, baz) Dog :: #import \"Dog\";",
            "except the selected names",
        ),
        ("map", "(new = old) value;", "new names"),
        ("except", " .[\"foo\"] value;", "except the selected names"),
        ("except", "", "except the selected names"),
    ] {
        let text = format!("using /* 🐕 */ ,\n {name}{suffix}");
        let offset = text.find(name).unwrap();

        for kind in ["plaintext", "markdown"] {
            let (mut server, main) = Setup::lean()
                .capabilities(json!({ "textDocument": { "hover": { "contentFormat": [kind] } } }))
                .open(&text);
            let hover = server.hover(&main, position(&text, offset + 2));

            hover.check(&[Has(description)]);
            assert_eq!(
                (hover.range.start, hover.range.end),
                (
                    position(&text, offset),
                    position(&text, offset + name.len())
                ),
                "{kind}: {text}"
            );
        }
    }
}

#[test]
fn filter_words_remain_ordinary_identifiers_outside_using_modifiers() {
    let text = "except :: 42; only :: 5; map :: 6;\nmain :: () { n := except + only + map; s := \"using,except(foo)\"; }\n// using,except(foo)\n";
    let (mut server, main) = Setup::lean().open(text);

    for marker in ["except +", "only +", "map;"] {
        server.hover(&main, marker).check(&[Lacks("Using filter")]);
        assert!(
            !server.definition(&main, marker).is_empty(),
            "{marker}: {text}"
        );
    }

    // In a string, and in a comment.
    for marker in ["\"using,ex|cept", "// using,ex|cept"] {
        let hover = server.try_hover(&main, marker);

        assert!(hover.is_none(), "{marker}: {text}{hover:?}");
    }
}
