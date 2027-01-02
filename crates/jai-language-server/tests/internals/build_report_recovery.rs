//! A replaced declaration the build calls has the program built again.

use jai_language_server::{Diagnostic, DiagnosticSeverity, DocumentUri, Session, TextChange};
use test_support::lsp::{open_from_disk, project, workspace_session};

use crate::build_report_recovery::through_a_helper;

fn shown(s: &Session, uri: &DocumentUri) -> Vec<(DiagnosticSeverity, String)> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .map(|d: Diagnostic| (d.severity, d.message))
        .collect()
}

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    let edit = TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    };

    s.change(uri, version, &[edit]).unwrap();
}

/// A procedure the build program calls, pasted over with another that names a different file:
/// the program is built again (no declaration is replaced in the kept compile, and the server
/// counts why) and the new file is the one built.
#[test]
fn a_declaration_the_build_calls_is_built_again_when_replaced() {
    let dir = project(
        "replaced-helper",
        &[
            ("build.jai", &through_a_helper("src/a.jai")),
            (
                "src/a.jai",
                "#import \"Basic\";\nmain :: () {\n    only_in_a := 1;\n}\n",
            ),
            (
                "src/b.jai",
                "#import \"Basic\";\nmain :: () {\n    only_in_b := 2;\n}\n",
            ),
        ],
    );
    let mut s = workspace_session(&dir);
    let (build_uri, _) = open_from_disk(&mut s, &dir, "build.jai");
    let (a, _) = open_from_disk(&mut s, &dir, "src/a.jai");
    let (b, _) = open_from_disk(&mut s, &dir, "src/b.jai");
    let mentions = |s: &Session, uri: &DocumentUri, name: &str| {
        shown(s, uri).iter().any(|(_, m)| m.contains(name))
    };

    assert!(mentions(&s, &a, "only_in_a"));

    let compiled = s.compile_counts().0;
    let replaced = s.compile_work().declarations;
    // The procedure replaced, and another declaration pasted beside it.
    let text = through_a_helper("src/b.jai") + "unrelated :: () -> int { return 1; }\n";

    replace(&mut s, &build_uri, 2, &text);
    assert!(mentions(&s, &b, "only_in_b"));
    assert!(!mentions(&s, &a, "only_in_a"));
    assert!(
        s.compile_counts().0 > compiled,
        "the program was built again"
    );
    assert_eq!(s.compile_work().declarations, replaced);
    assert!(
        s.compile_work().fallbacks.total() > 0,
        "{:?}",
        s.compile_work().fallbacks
    );
}
