//! A call whose argument does not fit is an error at the call, in the file that has it. The file
//! that declares the procedure shows no error for it: the declaration is not wrong.
use jai_language_server::{DiagnosticCode, DiagnosticSeverity, Limits, Session};
use test_support::lsp::{environment, project, uri_of};

const LIB: &str = "needs :: (name: string) -> bool {\n    return name.count > 0;\n}\n";
const MAIN: &str = "#load \"lib.jai\";\nmain :: () {\n    needs(3);\n}\n";

fn checks(s: &Session, file: &str, dir: &std::path::Path) -> Vec<(u32, DiagnosticSeverity)> {
    s.diagnostics(&uri_of(&dir.join(file)))
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| (d.range.start.line, d.severity))
        .collect()
}

#[test]
fn a_call_mismatch_is_anchored_at_the_call_and_not_at_the_declaration() {
    let dir = project(
        "call-mismatch-anchor",
        &[("lib.jai", LIB), ("main.jai", MAIN)],
    );
    let mut s = Session::with_environment(Limits::default(), environment());

    s.open(uri_of(&dir.path().join("lib.jai")), 1, LIB.into())
        .unwrap();
    s.open(uri_of(&dir.path().join("main.jai")), 1, MAIN.into())
        .unwrap();

    assert_eq!(
        checks(&s, "main.jai", dir.path()),
        [(2, DiagnosticSeverity::Error)]
    );
    assert_eq!(checks(&s, "lib.jai", dir.path()), []);
}
