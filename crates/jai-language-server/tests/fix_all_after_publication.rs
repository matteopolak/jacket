//! `source.fixAll.jailint` asked for by name is answered with the fixes of the lints the client
//! is shown, also when no compile of the text is kept (the compiles are deferred in the editor,
//! and a request does not make one unless it asks for this action).
use jai_language_server::lints::ActionContext;
use jai_language_server::{DiagnosticCode, DocumentUri, Limits, Position, Range, Session};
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
    let mut session = Session::with_environment(Limits::default(), environment());

    session.defer_compiles(true);
    let uri = file_uri("/fix-all/lint.jai");

    session.open(uri.clone(), 1, LINT.into()).unwrap();
    (session, uri)
}

#[test]
fn fix_all_is_offered_after_the_lints_were_published() {
    let (session, uri) = session();
    let lints = session
        .publications()
        .into_iter()
        .flat_map(|(_, _, diagnostics)| diagnostics)
        .filter(|d| matches!(d.code, DiagnosticCode::Lint(_)))
        .count();

    assert_eq!(lints, 1);
    assert_eq!(fix_all_titles(&session, &uri), ["Fix 1 lint problem"]);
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
