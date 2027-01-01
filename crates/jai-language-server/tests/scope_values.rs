//! Editor support for `Scope` values in macros: completion, hover, definition and errors for
//! `scope.name`, which looks `name` up as if it were written in that scope.
use test_support::lsp::server::{
    Completion, Doc,
    Expect::{Has, Is},
    Item, Server, Setup,
};

/// The completion items at the `|` of `source`.
fn completion(source: &str) -> Completion {
    let (mut server, main) = Setup::lean().open(&source.replace('|', ""));

    server.completion(&main, source)
}

fn items(source: &str) -> Vec<Item> {
    completion(source).items
}

fn opened(text: &str) -> (Server, Doc) {
    Setup::lean().open(text)
}

/// A macro that reads from a `Scope` argument, called from two procedures that each declare
/// `depth` and one name of their own.
const TWO_SITES: &str = "report :: (outer: Scope) #expand {\n    x := outer.|depth;\n}\n\
first :: () {\n    depth := 1;\n    only_first := 1;\n    report(#scope_current);\n}\n\
second :: () {\n    depth := 1;\n    only_second := 1;\n    report(#scope_current);\n}\n";

#[test]
fn a_scope_parameter_offers_the_names_of_the_scope_it_is_given() {
    completion(
        "report :: (outer: Scope) #expand {\n    x := outer.|depth;\n}\n\
         main :: () {\n    depth := 1;\n    other := 2;\n    report(#scope_current);\n}\n",
    )
    .check(&["depth", "other"], &[]);
}

#[test]
fn a_scope_caller_parameter_offers_the_names_of_the_call_site() {
    completion(
        "report :: (inner := #scope_caller) #expand {\n    x := inner.|depth;\n}\n\
         main :: () {\n    depth := 1;\n    report();\n}\n",
    )
    .check(&["depth"], &[]);
}

#[test]
fn names_found_at_every_call_site_are_offered_plainly() {
    let items = items(TWO_SITES);
    let depth = items.iter().find(|i| i.label == "depth").expect("depth");

    assert!(
        !depth.detail.contains("call site"),
        "{TWO_SITES}\n{}",
        depth.detail
    );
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
        "{TWO_SITES}\n{}",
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

    assert!(key("depth") < key("only_first"), "{TWO_SITES}\n{items:#?}");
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
    let (mut server, main) = opened(DISAGREE);
    let found = server.definition(&main, "foo;");
    let mut lines: Vec<u32> = found.iter().map(|l| l.range.start.line).collect();

    lines.sort_unstable();
    assert_eq!(lines, [4, 8], "{DISAGREE}\n{found:?}");
}

#[test]
fn hover_shows_the_declaration_at_each_call_site() {
    let (mut server, main) = opened(DISAGREE);

    server
        .hover(&main, "foo;")
        .check(&[Has("s64"), Has("float")]);
}

#[test]
fn a_name_missing_at_one_call_site_is_reported_there_with_a_note_in_the_body() {
    let text = "report :: (c := #scope_caller) #expand {\n    x := c.foo;\n}\n\
first :: () {\n    foo := 1;\n    report();\n}\n\
second :: () {\n    report();\n}\n";
    let (mut server, main) = opened(text);
    let found = server.diagnostics(&main);
    let at_call = found
        .iter()
        .find(|d| d.range.start.line == 8)
        .unwrap_or_else(|| panic!("{text}\n{found:#?}"));

    assert!(
        at_call.message.contains("`foo` is not declared"),
        "{text}\n{at_call:?}"
    );
    assert_eq!(at_call.related.len(), 1, "{text}\n{at_call:?}");
    assert_eq!(
        at_call.related[0].0.range.start.line, 1,
        "{text}\n{at_call:?}"
    );
    // Severity 1 is an error.
    assert!(
        !found
            .iter()
            .any(|d| d.range.start.line == 5 && d.severity == 1),
        "{text}\n{found:#?}"
    );
}

#[test]
fn a_dot_with_nothing_typed_yet_offers_the_names_too() {
    completion(
        "report :: (outer: Scope) #expand {\n    x := outer.|;\n}\n\
         main :: () {\n    depth := 1;\n    report(#scope_current);\n}\n",
    )
    .check(&["depth"], &[]);
}

#[test]
fn locals_declared_after_the_call_are_not_offered() {
    completion(
        "report :: (outer: Scope) #expand {\n    x := outer.|;\n}\n\
         main :: () {\n    before := 1;\n    report(#scope_current);\n    after := 2;\n}\n",
    )
    .check(&["before"], &["after"]);
}

/// The scope is handed on through a second macro before it is read.
const FORWARDED: &str = "read_depth :: (outer: Scope, label: string) #expand {\n    x := outer.|depth;\n}\n\
with_scope :: (caller := #scope_caller) #expand {\n    read_depth(caller, \"caller\");\n}\n\
main :: () {\n    depth := 7;\n    with_scope();\n}\n";

#[test]
fn a_scope_handed_on_by_another_macro_offers_the_names_of_the_original_call_site() {
    completion(FORWARDED).check(&["depth"], &[]);
}

#[test]
fn hover_and_definition_work_on_a_scope_handed_on_by_another_macro() {
    let text = FORWARDED.replace('|', "");
    let (mut server, main) = opened(&text);
    let found = server.definition(&main, "depth;");

    assert_eq!(found.len(), 1, "{text}\n{found:?}");
    assert_eq!(found[0].range.start, main.position("depth := 7"), "{text}");
    server.hover(&main, "depth;").check(&[Is("depth: s64")]);
}

#[test]
fn a_scope_in_a_loaded_file_of_a_program_with_many_imports_offers_the_names_of_the_call_site() {
    let loaded = "#import \"Basic\";\nread_depth :: (outer: Scope, label: string) #expand {\n    print(\"% depth is %\\n\", label, outer.|depth);\n}\n\
with_scope :: (caller := #scope_caller) #expand {\n    read_depth(caller, \"caller\");\n}\n\
demo :: () {\n    depth := 7;\n    with_scope();\n}\n";
    let part = loaded.replace('|', "");
    let mut server = Setup::stdlib()
        .project(&[
            (
                "main.jai",
                "#import \"Basic\";\n#import \"Math\";\n#load \"part.jai\";\nmain :: () {\n    demo();\n}\n",
            ),
            ("part.jai", &part),
        ])
        .start();
    let doc = server.open_disk("part.jai");

    server.completion(&doc, loaded).check(&["depth"], &[]);
}

/// The folder is reached through a symbolic link, as a home folder on another disk is: the
/// document's path is not the one the compile read the file under. The long list of a scope's
/// names is cut to the best, and the names of this file still rank first.
#[cfg(unix)]
#[test]
#[cfg_attr(miri, ignore)]
fn names_of_this_file_rank_first_in_a_list_cut_short_when_the_folder_is_a_symbolic_link() {
    let loaded = "#import \"Basic\";\nread_depth :: (outer: Scope) #expand {\n    x := outer.|depth;\n}\n\
demo :: () {\n    depth := 7;\n    read_depth(#scope_current);\n}\n";
    let part = loaded.replace('|', "");
    let real = test_support::lsp::project(
        "scope-link-real",
        &[
            (
                "main.jai",
                "#import \"Basic\";\n#import \"Math\";\n#load \"part.jai\";\nmain :: () {\n    demo();\n}\n",
            ),
            ("part.jai", &part),
        ],
    );
    let links = test_support::TempDir::new("jailsp-scope-link");
    let link = links.path().join("linked");

    std::os::unix::fs::symlink(real.path(), &link).unwrap();

    let mut server = Setup::stdlib().workspace_at(&link).start();
    let doc = server.open_disk("part.jai");

    let list = server.completion(&doc, loaded);

    assert!(list.is_incomplete, "the list is not cut short: {loaded}");
    assert_eq!(list.labels().first(), Some(&"depth"), "{loaded}");
    server.hover(&doc, loaded).check(&[Is("depth: s64")]);
    let found = server.definition(&doc, loaded);

    assert_eq!(found.len(), 1, "{loaded}\n{found:?}");
    assert_eq!(found[0].range.start, doc.position("depth := 7"), "{loaded}");
}

#[test]
fn scope_names_sort_by_nearness_with_imports_last() {
    let source = "#import \"Basic\";\nglobal_count := 1;\n\
report :: (outer: Scope) #expand {\n    x := outer.|;\n}\n\
main :: (param: int) {\n    local := 1;\n    report(#scope_current);\n}\n";
    let text = source.replace('|', "");
    let mut server = Setup::stdlib().project(&[("main.jai", &text)]).start();
    let main = server.open_disk("main.jai");
    let items = server.completion(&main, source).items;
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
            .filter(|i| !imported.iter().any(|other| std::ptr::eq(*other, *i)))
            .all(|i| i.sort_text < imported[0].sort_text),
        "{items:#?}"
    );
}
