//! An instance that an edit took away no longer counts as a check of the polymorph's body: the
//! session answers as a fresh one, where nothing checked it.
use test_support::lsp::server::{Doc, Server, Setup, edited_like_fresh};

fn messages(server: &mut Server, doc: &Doc) -> Vec<String> {
    let found = server.diagnostics(doc);

    found.into_iter().map(|d| d.message).collect()
}

#[test]
fn removing_the_only_call_of_a_polymorph_answers_like_a_fresh_session() {
    let program = |body: &str| {
        format!(
            "#import \"Basic\";\n\nwiden :: (value: $T) -> s64 {{\n    return cast(s64) value;\n}}\n\nmain :: () {{\n{body}}}\n"
        )
    };
    let (before, after) = (program("    print(\"%\\n\", widen(3));\n"), program("\n"));

    edited_like_fresh(Setup::stdlib, &before, &after, messages);
}
