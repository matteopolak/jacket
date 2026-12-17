//! Things marked `#deprecated` are struck through: the use's diagnostic, its completion item and
//! its semantic token.
use jai_language_server::{DiagnosticCode, DiagnosticSeverity, Session};
use test_support::lsp::{cursor, file_uri, lean_session};

const SOURCE: &str = "\
old_name :: () -> int #deprecated { return 1; }
fresh_name :: () -> int { return 2; }
with_option :: (a: int, stale := 2 #deprecated \"use fresh\") -> int { return a + stale; }
main :: () {
    x := old_name() + fresh_name();
    y := with_option(1, stale = 3);
}
";

fn opened(text: &str) -> (Session, jai_language_server::DocumentUri) {
    let mut session = lean_session();
    let uri = file_uri("/deprecated/main.jai");

    session.open(uri.clone(), 1, text.into()).unwrap();
    (session, uri)
}

#[test]
fn a_use_of_a_deprecated_declaration_is_a_tagged_warning() {
    let (session, uri) = opened(SOURCE);
    let found: Vec<_> = session
        .diagnostics(&uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::rule("deprecated_use"))
        .collect();

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .all(|d| d.severity == DiagnosticSeverity::Warning)
    );
    assert!(
        found
            .iter()
            .any(|d| d.message.contains("`old_name` is deprecated"))
    );
    assert!(
        found
            .iter()
            .any(|d| d.message.contains("`stale` is deprecated"))
    );
}

#[test]
fn completion_marks_deprecated_names_and_parameters() {
    let (text, at) = cursor(&SOURCE.replace("x := old_name()", "x := |old_name()"));
    let mut session = lean_session();
    let uri = file_uri("/deprecated/completion.jai");

    session.open(uri.clone(), 1, text).unwrap();
    let items = session.completion(&uri, at).unwrap().items;
    let flag = |label: &str| {
        items
            .iter()
            .find(|i| i.label == label)
            .map(|i| i.deprecated)
    };

    assert_eq!(flag("old_name"), Some(true));
    assert_eq!(flag("fresh_name"), Some(false));

    let (text, at) = cursor(&SOURCE.replace("stale = 3", "sta|"));
    let mut session = lean_session();
    let uri = file_uri("/deprecated/parameters.jai");

    session.open(uri.clone(), 1, text).unwrap();
    let items = session.completion(&uri, at).unwrap().items;

    assert_eq!(
        items
            .iter()
            .find(|i| i.label == "stale")
            .map(|i| i.deprecated),
        Some(true),
        "{:?}",
        items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
}

#[test]
fn semantic_tokens_carry_the_deprecated_modifier_on_uses() {
    let (session, uri) = opened(SOURCE);
    let tokens = session.semantic_tokens(&uri).unwrap();
    let marked: Vec<(u32, u32)> = tokens
        .iter()
        .filter(|t| t.deprecated)
        .map(|t| (t.position.line, t.position.character))
        .collect();

    // `old_name` on line 4 and `stale` on line 5; `fresh_name` and the declarations are plain.
    assert!(marked.contains(&(4, 9)), "{marked:?}");
    assert!(marked.contains(&(5, 24)), "{marked:?}");
    assert!(
        !marked.iter().any(|&(line, _)| line == 0 || line == 1),
        "{marked:?}"
    );
}

/// The `[lint]` levels of a `jacket.toml` apply to the rules `jaic` owns, as they do to `jaic`.
#[test]
fn a_jacket_toml_level_sets_how_a_deprecated_use_is_shown() {
    let deprecated = |setting: &str| {
        let dir = test_support::lsp::project(
            "deprecated-levels",
            &[
                ("main.jai", SOURCE),
                ("jacket.toml", &format!("[lint.rules]\n{setting}\n")),
            ],
        );
        let mut s = test_support::lsp::session();

        s.set_workspace_folders(vec![dir.to_path_buf()]);
        let main = test_support::lsp::uri_of(&dir.join("main.jai"));

        s.open(main.clone(), 1, SOURCE.into()).unwrap();
        s.diagnostics(&main)
            .unwrap()
            .into_iter()
            .filter(|d| d.code == DiagnosticCode::rule("deprecated_use"))
            .map(|d| d.severity)
            .collect::<Vec<_>>()
    };

    assert!(deprecated("deprecated_use = \"allow\"").is_empty());
    assert_eq!(
        deprecated("deprecated_use = \"deny\""),
        [DiagnosticSeverity::Error; 2]
    );
    // The name the rule had before the registry still sets it.
    assert!(deprecated("\"deprecated-use\" = \"allow\"").is_empty());
}
