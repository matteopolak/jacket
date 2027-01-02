//! `source.fixAll.jailint` asked for by name is answered with the fixes of the lints the client
//! is shown.
use jai_language_server::{Position, Range};
use test_support::lsp::server::{Doc, Server, Setup};

pub(crate) const LINT: &str = "#import \"Basic\";\n\
is_ready :: () -> bool { return true; }\n\
main :: () {\n\
    ready := is_ready();\n\
    if ready == true print(\"ready\\n\");\n\
}\n";

pub(crate) fn everything() -> Range {
    Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: 99,
            character: 0,
        },
    }
}


/// The codes that are not a lint rule's name.
const NOT_RULES: [&str; 8] = [
    "lexer",
    "parser",
    "source",
    "limit",
    "check",
    "not-in-program",
    "config",
    "",
];

/// A server on an editor's terms with `text` open, and the rules of the lints it published.
fn published_lints(text: &str) -> (Server, Doc, Vec<String>) {
    let (mut server, doc) = Setup::stdlib().defer_compiles().open(text);
    let rules = server
        .diagnostics(&doc)
        .into_iter()
        .filter(|d| !NOT_RULES.contains(&d.code.as_str()))
        .map(|d| d.code)
        .collect();

    (server, doc, rules)
}

fn offered_fix_all(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .code_actions_in(doc, everything(), Some(&["source.fixAll.jailint"]))
        .into_iter()
        .map(|a| a.title)
        .collect()
}

#[test]
fn fix_all_is_offered_after_the_lints_were_published() {
    let (mut server, doc, rules) = published_lints(LINT);

    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!(offered_fix_all(&mut server, &doc), ["Fix 1 lint problem"]);
}


/// The fixes of a rule `jaic` owns and of one `jailint` owns are one action, each with its
/// rule as the code of the diagnostic it fixes.
#[test]
fn fix_all_covers_the_rules_of_both_owners() {
    let text = LINT.replace("ready := is_ready", "spare := 4;\nready := is_ready");
    let (mut server, doc, rules) = published_lints(&text);

    assert!(
        rules.iter().any(|rule| rule == "unused_variable"),
        "{rules:?}"
    );
    assert!(
        rules.iter().any(|rule| rule == "bool_comparison"),
        "{rules:?}"
    );
    assert_eq!(offered_fix_all(&mut server, &doc), ["Fix 2 lint problems"]);
}
