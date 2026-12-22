//! The names a `using,map` import brings in are not errors of the declarations that needed
//! them while the mapper had not run: a declaration that failed and was tried again once the
//! names were there has no error left from the first try.
use jai_language_server::DiagnosticSeverity;
use test_support::lsp::{project, session, uri_of};

#[test]
fn a_global_that_needs_a_mapped_name_has_no_error_once_the_import_is_mapped() {
    let main =
        include_str!("../../../tests/compiler/language/cases/import-map-late-names/main.jai");
    let net = include_str!(
        "../../../tests/compiler/language/cases/import-map-late-names/modules/Net_Pack.jai"
    );
    let settings = "[project]\nentry = [\"main.jai\"]\n";
    let dir = project(
        "mapped-names",
        &[
            ("jacket.toml", settings),
            ("main.jai", main),
            ("modules/Net_Pack.jai", net),
        ],
    );
    let mut s = session();
    let uri = uri_of(&dir.path().join("main.jai"));

    s.open(uri_of(&dir.path().join("jacket.toml")), 1, settings.into())
        .unwrap();
    s.open(uri.clone(), 1, main.into()).unwrap();

    let errors: Vec<String> = s
        .diagnostics(&uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message)
        .collect();

    assert!(errors.is_empty(), "{errors:?}");
}
