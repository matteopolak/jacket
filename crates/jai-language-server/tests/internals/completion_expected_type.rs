//! Ranking while a session defers its compiles.

use jai_language_server::CompletionItem;
use test_support::lsp::{cursor, file_uri, lean_session};

use crate::completion_expected_type::{before, sorted};

mod deferred {
    use super::*;

    const SOURCE: &str = "main :: () { a_name: string = \"\"; z_flag := true; x: bool = |; }";

    /// [`super::order`] for the items of a `Session`.
    fn session_order(mut items: Vec<CompletionItem>) -> Vec<String> {
        items.sort_by(|a, b| {
            let key = |i: &CompletionItem| i.sort_text.clone().unwrap_or_else(|| i.label.clone());
            key(a).cmp(&key(b))
        });
        items.into_iter().map(|i| i.label).collect()
    }

    #[test]
    fn a_request_does_not_compile_for_ranking_and_the_next_one_is_ranked() {
        let (text, at) = cursor(SOURCE);
        let mut session = lean_session();

        session.defer_compiles(true);
        let uri = file_uri("/expected-type/deferred.jai");

        session.open(uri.clone(), 1, text).unwrap();
        // The diagnostics compile the program; the names come from it.
        session.publications();
        let compiles = session.compile_counts().0;
        let first = session.completion(&uri, at).unwrap();

        assert_eq!(
            session.compile_counts().0,
            compiles,
            "no compile in the request"
        );
        assert!(first.is_incomplete);
        assert!(session.compile_pending());
        let unranked = session_order(first.items);

        assert!(before(&unranked, "a_name", "z_flag"), "{unranked:?}");
        session.warm_pending();
        assert!(!session.compile_pending());
        let compiles = session.compile_counts().0;
        let second = session.completion(&uri, at).unwrap();

        assert_eq!(
            session.compile_counts().0,
            compiles,
            "ranked from the cache"
        );
        let order = session_order(second.items);

        assert!(before(&order, "z_flag", "a_name"), "{order:?}");
    }

    #[test]
    fn a_statement_start_asks_no_compile() {
        let (text, at) = cursor("main :: () { a_name := 1; a|; }");
        let mut session = lean_session();

        session.defer_compiles(true);
        let uri = file_uri("/expected-type/statement.jai");

        session.open(uri.clone(), 1, text).unwrap();
        session.publications();
        let compiles = session.compile_counts().0;
        let answer = session.completion(&uri, at).unwrap();

        assert_eq!(session.compile_counts().0, compiles);
        assert!(!session.compile_pending());
        assert!(answer.items.iter().any(|i| i.label == "a_name"));
    }

    #[test]
    fn without_deferring_the_first_request_is_ranked() {
        let order = sorted(SOURCE);

        assert!(before(&order, "z_flag", "a_name"), "{order:?}");
    }
}
