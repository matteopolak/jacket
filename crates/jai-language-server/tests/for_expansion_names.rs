//! The name after `for :` in `for :utf8_iter LYRICS { ... }` is a `for_expansion` macro: it
//! navigates, hovers, is found by references and renamed, and is highlighted like a macro.
use jai_language_server::SemanticTokenKind;
use test_support::lsp::server::{Expect::*, Setup};

const ITER: &str = "utf8_iter :: (s: string, body: Code, flags: For_Flags) #expand {\n    \
    for i: 0..s.count - 1 {\n        `it := s[i];\n        `it_index := i;\n        #insert body;\n    }\n}\n";

fn same_file(text: &str) -> String {
    format!(
        "#import \"Basic\";\n{ITER}LYRICS :: \"abc\";\nmain :: () {{\n    \
         for :utf8_iter LYRICS {{\n        print(\"%\\n\", it);\n    }}\n    \
         for :utf8_iter LYRICS {{ print(\"%\\n\", it_index); }}\n}}\n{text}"
    )
}

fn check(files: &[(&str, &str)], decl_file: &str) {
    let mut server = Setup::stdlib().project(files).start();
    let main = server.open_disk("main.jai");
    let diagnostics = server.diagnostics(&main);

    assert!(
        diagnostics.iter().all(|d| d.severity != 1),
        "{diagnostics:?}"
    );
    // On the name in the first of the two `for :utf8_iter`.
    let on = "for :ut|f8_iter LYRICS {\n";
    let found = server.definition(&main, on);

    assert!(
        found.len() == 1 && found[0].uri.ends_with(decl_file),
        "definition: {found:?}"
    );
    server.hover(&main, on).check(&[Has("utf8_iter")]);
    let refs = server.references(&main, on);
    let in_use = refs.iter().filter(|l| l.uri == main.uri()).count();
    let declared_here = usize::from(decl_file == "main.jai");

    assert_eq!(in_use, 2 + declared_here, "uses in this file: {refs:?}");
    assert!(
        refs.iter().any(|l| l.uri.ends_with(decl_file)),
        "declaration among references: {refs:?}"
    );
    // Rename reaches the declaration and both uses.
    let prepared = server.prepare_rename(&main, on);

    assert!(prepared.is_some(), "prepare_rename");
    let edits = server.rename(&main, on, "chars_of");
    let total: usize = edits.values().map(Vec::len).sum();

    assert_eq!(total, 3, "{edits:?}");
    // Semantic tokens: a function with the macro flag.
    let tokens = server.semantic_tokens(&main);
    let want = main.position("for :|utf8_iter LYRICS {\n");
    let token = tokens
        .iter()
        .find(|t| t.position == want)
        .unwrap_or_else(|| panic!("no token at {want:?}: {tokens:?}"));

    assert_eq!(token.kind, SemanticTokenKind::Function, "{token:?}");
    assert!(token.has("macro"), "{token:?}");
}

#[test]
fn custom_iterator_in_the_same_file() {
    check(&[("main.jai", &same_file(""))], "main.jai");
}

fn use_site(import: &str, call: &str) -> String {
    format!(
        "#import \"Basic\";\n{import}\nLYRICS :: \"abc\";\nmain :: () {{\n    \
         for :{call} LYRICS {{\n        print(\"%\\n\", it);\n    }}\n    \
         for :{call} LYRICS {{ print(\"%\\n\", it_index); }}\n}}\n"
    )
}

#[test]
fn custom_iterator_imported_from_a_module() {
    check(
        &[
            ("main.jai", &use_site("#import \"Iters\";", "utf8_iter")),
            ("modules/Iters/module.jai", ITER),
        ],
        "modules/Iters/module.jai",
    );
}
