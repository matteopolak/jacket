//! Editor support for `Scope` values in macros: completion, hover, definition and errors for
//! `scope.name`, which looks `name` up as if it were written in that scope.
use jai_language_server::{CompletionItem, Session};
use test_support::lsp::{at, cursor, file_uri, lean_session};

fn items(source: &str) -> Vec<CompletionItem> {
    let (text, at) = cursor(source);
    let mut session = lean_session();
    let uri = file_uri("/scopes/main.jai");

    session.open(uri.clone(), 1, text).unwrap();
    session.completion(&uri, at).unwrap().items
}

fn labels(source: &str) -> Vec<String> {
    items(source).into_iter().map(|i| i.label).collect()
}

fn opened(text: &str) -> (Session, jai_language_server::DocumentUri) {
    let mut session = lean_session();
    let uri = file_uri("/scopes/main.jai");

    session.open(uri.clone(), 1, text.into()).unwrap();
    (session, uri)
}

/// A macro that reads from a `Scope` argument, called from two procedures that each declare
/// `depth` and one name of their own.
const TWO_SITES: &str = "report :: (outer: Scope) #expand {\n    x := outer.|depth;\n}\n\
first :: () {\n    depth := 1;\n    only_first := 1;\n    report(#scope_current);\n}\n\
second :: () {\n    depth := 1;\n    only_second := 1;\n    report(#scope_current);\n}\n";

#[test]
fn a_scope_parameter_offers_the_names_of_the_scope_it_is_given() {
    let labels = labels(
        "report :: (outer: Scope) #expand {\n    x := outer.|depth;\n}\n\
         main :: () {\n    depth := 1;\n    other := 2;\n    report(#scope_current);\n}\n",
    );

    assert!(labels.contains(&"depth".to_string()), "{labels:?}");
    assert!(labels.contains(&"other".to_string()), "{labels:?}");
}

#[test]
fn a_scope_caller_parameter_offers_the_names_of_the_call_site() {
    let labels = labels(
        "report :: (inner := #scope_caller) #expand {\n    x := inner.|depth;\n}\n\
         main :: () {\n    depth := 1;\n    report();\n}\n",
    );

    assert!(labels.contains(&"depth".to_string()), "{labels:?}");
}

#[test]
fn names_found_at_every_call_site_are_offered_plainly() {
    let items = items(TWO_SITES);
    let depth = items.iter().find(|i| i.label == "depth").expect("depth");

    assert!(!depth.detail.contains("call site"), "{}", depth.detail);
}

#[test]
fn names_found_at_some_call_sites_say_how_many() {
    let items = items(TWO_SITES);
    let first = items
        .iter()
        .find(|i| i.label == "only_first")
        .expect("only_first");

    assert!(
        first.detail.contains("1 of 2 call sites"),
        "{}",
        first.detail
    );
}

#[test]
fn partial_names_sort_after_the_names_every_call_site_has() {
    let items = items(TWO_SITES);
    let key = |label: &str| {
        let item = items.iter().find(|i| i.label == label).unwrap();

        item.sort_text.clone().unwrap_or_else(|| item.label.clone())
    };

    assert!(key("depth") < key("only_first"), "{items:#?}");
}

/// The macro of `TWO_SITES` with a file-level name beside it.
const TWO_SITES_AND_A_GLOBAL: &str = "global_count := 1;\n\
report :: (c := #scope_caller) #expand {\n    x := c.|depth;\n}\n\
first :: () {\n    depth := 1;\n    only_first := 1;\n    report();\n}\n\
second :: () {\n    depth := 2;\n    report();\n}\n";

#[test]
fn a_local_only_some_call_sites_declare_sorts_before_file_names() {
    let items = items(TWO_SITES_AND_A_GLOBAL);
    let key = |label: &str| {
        let item = items
            .iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("{label} missing: {items:#?}"));

        item.sort_text.clone().unwrap_or_else(|| item.label.clone())
    };

    assert!(key("depth") < key("only_first"), "{items:#?}");
    assert!(key("only_first") < key("global_count"), "{items:#?}");
    assert!(key("only_first") < key("first"), "{items:#?}");
}

const DISAGREE: &str = "report :: (c := #scope_caller) #expand {\n    x := c.foo;\n}\n\
first :: () {\n    foo := 1;\n    report();\n}\n\
second :: () {\n    foo := 2.0;\n    report();\n}\n";

#[test]
fn definition_lists_the_declaration_at_each_call_site() {
    let (session, uri) = opened(DISAGREE);
    let found = session.definition(&uri, at(DISAGREE, "foo;")).unwrap();
    let mut lines: Vec<u32> = found.iter().map(|l| l.range.start.line).collect();

    lines.sort_unstable();
    assert_eq!(lines, [4, 8], "{found:?}");
}

#[test]
fn hover_shows_the_declaration_at_each_call_site() {
    let (session, uri) = opened(DISAGREE);
    let text = session
        .hover(&uri, at(DISAGREE, "foo;"))
        .unwrap()
        .expect("hover")
        .contents
        .value;

    assert!(text.contains("s64"), "{text}");
    assert!(text.contains("float"), "{text}");
}

#[test]
fn a_name_missing_at_one_call_site_is_reported_there_with_a_note_in_the_body() {
    let text = "report :: (c := #scope_caller) #expand {\n    x := c.foo;\n}\n\
first :: () {\n    foo := 1;\n    report();\n}\n\
second :: () {\n    report();\n}\n";
    let (session, uri) = opened(text);
    let found = session.diagnostics(&uri).unwrap();
    let at_call = found
        .iter()
        .find(|d| d.range.start.line == 8)
        .unwrap_or_else(|| panic!("{found:#?}"));

    assert!(
        at_call.message.contains("`foo` is not declared"),
        "{at_call:?}"
    );
    assert_eq!(at_call.related.len(), 1, "{at_call:?}");
    assert_eq!(at_call.related[0].range.start.line, 1, "{at_call:?}");
    assert!(
        !found.iter().any(|d| d.range.start.line == 5
            && d.severity == jai_language_server::DiagnosticSeverity::Error),
        "{found:#?}"
    );
}

#[test]
fn a_dot_with_nothing_typed_yet_offers_the_names_too() {
    let labels = labels(
        "report :: (outer: Scope) #expand {\n    x := outer.|;\n}\n\
         main :: () {\n    depth := 1;\n    report(#scope_current);\n}\n",
    );

    assert!(labels.contains(&"depth".to_string()), "{labels:?}");
}

#[test]
fn locals_declared_after_the_call_are_not_offered() {
    let labels = labels(
        "report :: (outer: Scope) #expand {\n    x := outer.|;\n}\n\
         main :: () {\n    before := 1;\n    report(#scope_current);\n    after := 2;\n}\n",
    );

    assert!(labels.contains(&"before".to_string()), "{labels:?}");
    assert!(!labels.contains(&"after".to_string()), "{labels:?}");
}

/// The scope is handed on through a second macro before it is read.
const FORWARDED: &str = "read_depth :: (outer: Scope, label: string) #expand {\n    x := outer.|depth;\n}\n\
with_scope :: (caller := #scope_caller) #expand {\n    read_depth(caller, \"caller\");\n}\n\
main :: () {\n    depth := 7;\n    with_scope();\n}\n";

#[test]
fn a_scope_handed_on_by_another_macro_offers_the_names_of_the_original_call_site() {
    let labels = labels(FORWARDED);

    assert!(labels.contains(&"depth".to_string()), "{labels:?}");
}

#[test]
fn hover_and_definition_work_on_a_scope_handed_on_by_another_macro() {
    let text = FORWARDED.replace('|', "");
    let (session, uri) = opened(&text);
    let found = session.definition(&uri, at(&text, "depth;")).unwrap();

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start, at(&text, "depth := 7"), "{found:?}");
    let hover = session.hover(&uri, at(&text, "depth;")).unwrap().unwrap();

    assert_eq!(hover.contents.value, "depth: s64");
}

#[test]
fn a_scope_in_a_loaded_file_of_a_program_with_many_imports_offers_the_names_of_the_call_site() {
    let loaded = "#import \"Basic\";\nread_depth :: (outer: Scope, label: string) #expand {\n    print(\"% depth is %\\n\", label, outer.|depth);\n}\n\
with_scope :: (caller := #scope_caller) #expand {\n    read_depth(caller, \"caller\");\n}\n\
demo :: () {\n    depth := 7;\n    with_scope();\n}\n";
    let (loaded, position) = cursor(loaded);
    let dir = test_support::lsp::project(
        "scope-loaded",
        &[
            (
                "main.jai",
                "#import \"Basic\";\n#import \"Math\";\n#load \"part.jai\";\nmain :: () {\n    demo();\n}\n",
            ),
            ("part.jai", &loaded),
        ],
    );
    let mut session = test_support::lsp::workspace_session(dir.path());
    let (uri, _) = test_support::lsp::open_from_disk(&mut session, dir.path(), "part.jai");
    let labels: Vec<String> = session
        .completion(&uri, position)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.label)
        .collect();

    assert!(labels.contains(&"depth".to_string()), "{labels:?}");
}

/// The folder is reached through a symbolic link, as a home folder on another disk is: the
/// document's path is not the one the compile read the file under. The long list of a scope's
/// names is cut to the best, and the names of this file still rank first.
#[cfg(unix)]
#[test]
#[cfg_attr(miri, ignore)]
fn names_of_this_file_rank_first_in_a_list_cut_short_when_the_folder_is_a_symbolic_link() {
    let (loaded, position) = cursor(
        "#import \"Basic\";\nread_depth :: (outer: Scope) #expand {\n    x := outer.|depth;\n}\n\
demo :: () {\n    depth := 7;\n    read_depth(#scope_current);\n}\n",
    );
    let real = test_support::lsp::project(
        "scope-link-real",
        &[
            (
                "main.jai",
                "#import \"Basic\";\n#import \"Math\";\n#load \"part.jai\";\nmain :: () {\n    demo();\n}\n",
            ),
            ("part.jai", &loaded),
        ],
    );
    let links = test_support::TempDir::new("jailsp-scope-link");
    let link = links.path().join("linked");

    std::os::unix::fs::symlink(real.path(), &link).unwrap();

    let mut session = test_support::lsp::workspace_session(&link);
    let (uri, _) = test_support::lsp::open_from_disk(&mut session, &link, "part.jai");
    let list = session.completion(&uri, position).unwrap();

    assert!(list.is_incomplete, "the list is not cut short");
    let labels: Vec<String> = list.items.into_iter().map(|i| i.label).collect();

    assert_eq!(
        labels.first().map(String::as_str),
        Some("depth"),
        "{labels:?}"
    );
    let hover = session.hover(&uri, position).unwrap().unwrap();

    assert_eq!(hover.contents.value, "depth: s64");
    let found = session.definition(&uri, position).unwrap();

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start, at(&loaded, "depth := 7"), "{found:?}");
}

#[test]
fn scope_names_sort_by_nearness_with_imports_last() {
    let (text, position) = cursor(
        "#import \"Basic\";\nglobal_count := 1;\n\
report :: (outer: Scope) #expand {\n    x := outer.|;\n}\n\
main :: (param: int) {\n    local := 1;\n    report(#scope_current);\n}\n",
    );
    let dir = test_support::lsp::project("scope-rank", &[("main.jai", &text)]);
    let mut session = test_support::lsp::workspace_session(dir.path());
    let (uri, _) = test_support::lsp::open_from_disk(&mut session, dir.path(), "main.jai");
    let items = session.completion(&uri, position).unwrap().items;
    let key = |label: &str| {
        let item = items
            .iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("{label} missing"));

        item.sort_text.clone().unwrap_or_else(|| item.label.clone())
    };

    assert!(
        key("local") < key("param"),
        "{} {}",
        key("local"),
        key("param")
    );
    assert!(
        key("param") < key("global_count"),
        "{} {}",
        key("param"),
        key("global_count")
    );
    // Builtins rank with the file's names; imported names come after both.
    let imported: Vec<_> = items
        .iter()
        .filter(|i| {
            i.sort_text
                .as_deref()
                .is_some_and(|k| k.starts_with("03000"))
        })
        .collect();

    assert!(!imported.is_empty(), "{items:#?}");
    assert!(
        items
            .iter()
            .filter(|i| !imported.contains(i))
            .all(|i| i.sort_text < imported[0].sort_text),
        "{items:#?}"
    );
}
