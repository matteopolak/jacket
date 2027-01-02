//! `source.fixAll.jailint` asked for by name is answered with the fixes of the lints the client
//! is shown, also when no compile of the text is kept (the compiles are deferred in the editor,
//! and a request does not make one unless it asks for this action).
use jai_language_server::lints::ActionContext;
use jai_language_server::{DocumentUri, Limits, Position, Range, Session};
use test_support::lsp::server::{Doc, Server, Setup};
use test_support::lsp::{environment, file_uri};

const LINT: &str = "#import \"Basic\";\n\
is_ready :: () -> bool { return true; }\n\
main :: () {\n\
    ready := is_ready();\n\
    if ready == true print(\"ready\\n\");\n\
}\n";

fn everything() -> Range {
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

fn fix_all_titles(session: &Session, uri: &DocumentUri) -> Vec<String> {
    let context = ActionContext {
        only: Some(vec!["source.fixAll.jailint".into()]),
        diagnostics: Vec::new(),
    };

    session
        .code_actions_in(uri, everything(), &context)
        .unwrap()
        .into_iter()
        .map(|a| a.title)
        .collect()
}

fn session() -> (Session, DocumentUri) {
    let mut session = Session::new(Limits::default(), environment());

    session.defer_compiles(true);
    let uri = file_uri("/fix-all/lint.jai");

    session.open(uri.clone(), 1, LINT.into()).unwrap();
    (session, uri)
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

/// The diagnostics the client shows can come from a compile that is no longer kept (another
/// program's check made room for it): the request must not answer with nothing.
#[test]
fn fix_all_is_offered_when_no_compile_of_the_text_is_kept() {
    let (session, uri) = session();

    assert_eq!(session.compile_counts().0, 0);
    assert_eq!(fix_all_titles(&session, &uri), ["Fix 1 lint problem"]);
}

/// The lightbulb asks for no kind and never compiles.
#[test]
fn the_lightbulb_does_not_compile() {
    let (session, uri) = session();

    session
        .code_actions_in(&uri, everything(), &ActionContext::default())
        .unwrap();
    assert_eq!(session.compile_counts().0, 0);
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
