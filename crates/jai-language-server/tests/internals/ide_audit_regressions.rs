//! The context kept for a failed import.

use jai_language_server::{Limits, Session};
use test_support::lsp::{at, file_uri};

use crate::ide_audit_regressions::audit_environment;

#[test]
fn invalid_module_argument_labels_keep_failed_context_without_fabricated_targets() {
    let uri = file_uri("/ide-audit/main.jai");
    let text = "Bad :: #import \"Configured\"(ABSENT=12);\nmain :: () {value:=Bad.value;}\n";
    let mut s = Session::new(Limits::default(), audit_environment());

    s.open(uri.clone(), 1, text.into()).unwrap();
    // The binding diagnostic may be attached to the module parameter header,
    // rather than this caller file. Empty local diagnostics cannot imply success.
    let coverage = s
        .semantic_coverage(&uri)
        .unwrap()
        .expect("analysis context");

    assert!(
        coverage.program_errors > 0 && !coverage.program_complete,
        "{coverage:?}"
    );
    assert_eq!(
        s.definition(&uri, at(text, "ABSENT=")).unwrap(),
        [] as [jai_language_server::Location; 0]
    );
}
