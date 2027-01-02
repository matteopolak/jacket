//! The names a `using,map` import brings in are not errors of the declarations that needed
//! them while the mapper had not run: a declaration that failed and was tried again once the
//! names were there has no error left from the first try.
use test_support::lsp::project;
use test_support::lsp::server::Setup;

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
    // No workspace folder is opened: the settings file is found from the documents.
    let mut server = Setup::stdlib().start();
    let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();

    server.open(&path("jacket.toml"), settings);
    let opened = server.open(&path("main.jai"), main);
    let errors: Vec<String> = server
        .diagnostics(&opened)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect();

    assert!(errors.is_empty(), "{errors:?}");
}
