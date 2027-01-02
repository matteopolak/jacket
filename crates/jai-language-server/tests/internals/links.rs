//! How often document links ask for the import options.

use jai_language_server::Session;
use test_support::lsp::file_uri;

#[test]
fn document_links_share_import_options_within_one_request() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = Arc::new(AtomicUsize::new(0));
    let mut environment = test_support::lsp::environment();
    let options = environment.options;
    let counted = calls.clone();

    environment.options = Arc::new(move |path| {
        counted.fetch_add(1, Ordering::Relaxed);
        options(path)
    });
    let mut s = Session::new(jai_language_server::Limits::default(), environment);
    let uri = file_uri("/link-options/main.jai");

    s.open(
        uri.clone(),
        1,
        "#import \"A\"; #import \"B\"; #load \"part.jai\";".into(),
    )
    .unwrap();

    for path in ["modules/A.jai", "modules/B.jai", "part.jai"] {
        s.open(file_uri(&format!("/link-options/{path}")), 1, String::new())
            .unwrap();
    }

    assert_eq!(s.document_links(&uri).unwrap().len(), 3);
    calls.store(0, Ordering::Relaxed);
    assert_eq!(s.document_links(&uri).unwrap().len(), 3);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "one import-path lookup for the whole request"
    );
}
