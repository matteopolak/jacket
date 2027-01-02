//! Stray files do not push out the project's compile.

use jai_language_server::{DocumentUri, Session};
use test_support::lsp::{open_file, position, project, uri_of};

/// Only for the test that counts compiles.
fn hover_at(s: &Session, uri: &DocumentUri, text: &str, marker: &str) -> String {
    let byte = text.find(marker).unwrap();

    s.hover(uri, position(text, byte))
        .unwrap()
        .expect("hover")
        .contents
        .value
}

#[test]
fn stray_files_do_not_push_out_the_projects_compile() {
    let folder = project(
        "stray",
        &[
            (
                "main.jai",
                "#import \"Basic\";\nmain :: () { total := 1; print(\"%\\n\", total); }\n",
            ),
            ("scratch/one.jai", "one :: 1;\n"),
            ("scratch/two.jai", "two :: 2;\n"),
        ],
    );
    let (mut s, main, main_text) = open_file(&folder, "main.jai");
    let mut strays = Vec::new();

    for name in ["scratch/one.jai", "scratch/two.jai"] {
        let path = folder.join(name);
        let text = std::fs::read_to_string(&path).unwrap();

        s.open(uri_of(&path), 1, text.clone()).unwrap();
        strays.push((uri_of(&path), text));
    }

    hover_at(&s, &main, &main_text, "total :=");

    for (uri, text) in &strays {
        hover_at(&s, uri, text, &text[..3]);
    }

    let (compiled, _) = s.compile_counts();

    hover_at(&s, &main, &main_text, "total :=");
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the project's compile was kept"
    );
}
