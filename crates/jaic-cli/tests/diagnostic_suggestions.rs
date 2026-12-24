//! How `jaic` prints the suggestions of a diagnostic (`jaic::source::Suggestion`): each is a
//! `help:` line, with the changed code under it in the rich layouts. Diagnostics without a
//! suggestion keep their plain `help:` lines. See `crates/jaic-syntax/src/diagnostics.rs`.

use test_support::TempDir;

/// `jaic -check` on `source`, with the diagnostics layout `layout` (empty for the plain one).
fn check(name: &str, source: &str, layout: &str) -> String {
    let dir = TempDir::new(name);

    std::fs::write(dir.join("t.jai"), source).unwrap();
    let mut command = test_support::jaic!();

    command
        .args(["-check", "t.jai", "-no_color"])
        .current_dir(&dir)
        .env_remove("FORCE_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("NO_COLOR")
        .env_remove("JAIC_DIAGNOSTICS");

    if !layout.is_empty() {
        command.env("JAIC_DIAGNOSTICS", layout);
    }

    String::from_utf8_lossy(&command.output().unwrap().stderr).into_owned()
}

#[track_caller]
fn assert_in_order(text: &str, needles: &[&str]) {
    let mut rest = text;

    for needle in needles {
        match rest.find(needle) {
            Some(at) => rest = &rest[at + needle.len()..],
            None => panic!("expected {needle:?} (in this order) in:\n{text}"),
        }
    }
}

const TYPO: &str =
    "#import \"Basic\";\nmain :: () {\n    counter := 1;\n    print(\"%\\n\", countr);\n}\n";

#[test]
fn a_replacement_is_a_help_line() {
    let plain = check("replacement-plain", TYPO, "");

    assert_in_order(
        &plain,
        &[
            "t.jai:4:18: error[unknown-identifier]: unknown identifier `countr`",
            "help: a similar name exists: `counter`",
        ],
    );
}

#[test]
fn a_replacement_shows_the_changed_code_in_the_rich_layouts() {
    let rich = check("replacement-rich", TYPO, "unicode");

    assert_in_order(
        &rich,
        &[
            "help: a similar name exists: `counter`",
            " 4 ~     print(\"%\\n\", counter);",
        ],
    );
}

#[test]
fn an_import_is_a_help_line_and_the_other_modules_one_more() {
    let output = check("import", "main :: () {\n    x := log(2.0);\n}\n", "");

    // The first module is the suggestion, the rest are named together after it.
    assert_in_order(
        &output,
        &[
            "error[unknown-identifier]: unknown identifier `log`",
            "help: `log` is declared in the `Basic` module: add `#import \"Basic\";` to this file",
            "help: other modules that declare `log`: `Math`, `Extensions/Testing`",
        ],
    );
    assert_eq!(output.matches("help:").count(), 2, "{output}");
}

#[test]
fn a_diagnostic_without_suggestions_keeps_its_plain_help() {
    let output = check(
        "plain-help",
        "main :: () {\n    x: s32 = 1;\n    y: s64 = x;\n    z: string = y;\n}\n",
        "",
    );

    assert!(
        output.contains("error[type-mismatch]: type mismatch"),
        "{output}"
    );
    assert!(!output.contains(" ~ "), "{output}");
}

const MACRO_TYPO: &str = "#import \"Basic\";\nshow :: () #expand {\n    counter := 1;\n    print(\"%\\n\", countr);\n}\nmain :: () {\n    show();\n}\n";

#[test]
fn a_misspelling_in_a_macro_body_is_corrected_where_it_is_written() {
    let rich = check("macro-replacement", MACRO_TYPO, "unicode");

    assert_in_order(
        &rich,
        &[
            "help: a similar name exists: `counter`",
            " 4 ~     print(\"%\\n\", counter);",
        ],
    );
    assert!(!rich.contains("`show()`"), "{rich}");
    assert!(!rich.contains("exists: `show`"), "{rich}");
}

#[test]
fn an_unknown_scope_member_in_a_macro_body_is_corrected_where_it_is_written() {
    let plain = check(
        "macro-scope-member",
        "#import \"Basic\";\nshow :: (caller := #scope_caller) #expand {\n    print(\"%\\n\", caller.countr);\n}\nmain :: () {\n    counter := 1;\n    show();\n}\n",
        "",
    );

    assert_in_order(
        &plain,
        &[
            "error[scope-member-unknown]",
            "help: a similar name exists: `counter`",
        ],
    );
    assert!(!plain.contains("exists: `show`"), "{plain}");
}

#[test]
fn a_scope_member_declared_after_the_call_is_not_found() {
    let plain = check(
        "macro-scope-later-local",
        "show :: (caller := #scope_caller) #expand {\n    x := caller.later;\n}\nmain :: () {\n    show();\n    later := 1;\n}\n",
        "",
    );

    assert!(plain.contains("error[scope-member-unknown]"), "{plain}");
}

#[test]
fn a_scope_member_declared_before_the_call_is_found() {
    let plain = check(
        "macro-scope-earlier-local",
        "show :: (caller := #scope_caller) #expand {\n    x := caller.earlier;\n}\nmain :: () {\n    earlier := 1;\n    show();\n}\n",
        "",
    );

    assert!(!plain.contains("error["), "{plain}");
}

#[test]
fn a_loop_label_that_is_the_index_says_loops_are_named_by_their_value() {
    let output = check(
        "loop-label",
        "main :: () {\n    a: [..] int;\n    for x, i: a remove i;\n}\n",
        "",
    );

    assert_in_order(
        &output,
        &[
            "error[remove-no-enclosing]: remove: no enclosing loop named `i`",
            "help: a loop is named by its value, not its index: the innermost one here is `x`",
        ],
    );
}

#[test]
fn a_statement_keyword_declared_as_a_name_says_it_is_a_keyword() {
    for (name, source) in [
        (
            "keyword-member",
            "S :: struct { remove: (x: int); }\nmain :: () {}\n",
        ),
        ("keyword-local", "main :: () {\n    remove := 1;\n}\n"),
        ("keyword-constant", "for :: 1;\nmain :: () {}\n"),
    ] {
        let output = check(name, source, "");

        assert_in_order(
            &output,
            &[
                "is a keyword and cannot be declared",
                "always starts a statement; use another name",
            ],
        );
    }
}

#[test]
fn a_module_member_that_is_only_there_with_a_prefix_is_named() {
    let output = check(
        "prefixed-member",
        "Io :: #import \"Extensions/Io\";\n\nmain :: () {\n    Io.listen(\"127.0.0.1:0\");\n}\n",
        "",
    );

    assert_in_order(
        &output,
        &[
            "module `Extensions/Io` has no exported member `listen`",
            "help: it declares `tcp_listen` and `unix_listen`",
        ],
    );
}
