//! Hover, signature help and the outline show the scope directive in front of a top-level
//! signature; completion details are the plain signature.
use test_support::lsp::server::{Expect::*, Setup, Symbol};

const PROGRAM: &str = "shown :: (a: int) -> int { return a; }

#scope_module
shared :: (a: int) -> int { return a; }

#scope_file
hidden :: (a: int) -> int { return a; }

main :: () {
    local :: (a: int) -> int { return a; }
    shown(1);
    shared(2);
    hidden(3);
    local(4);
}
";

#[test]
fn hover_shows_the_scope_directive() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    for (cursor, start) in [
        ("shown(1)", "#scope_export shown :: "),
        ("shared(2)", "#scope_module shared :: "),
        ("hidden(3)", "#scope_file hidden :: "),
    ] {
        server.hover(&main, cursor).check(&[StartsWith(start)]);
    }
}

#[test]
fn hover_on_a_local_procedure_shows_no_directive() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server
        .hover(&main, "local(4)")
        .check(&[StartsWith("local :: ")]);
}

#[test]
fn signature_help_shows_the_scope_directive() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    for (cursor, start) in [
        ("shown(|1", "#scope_export shown :: "),
        ("shared(|2", "#scope_module shared :: "),
        ("hidden(|3", "#scope_file hidden :: "),
        ("local(|4", "local :: "),
    ] {
        let help = server
            .signature_help(&main, cursor)
            .unwrap_or_else(|| panic!("no signature help at {cursor:?}"));
        let label = &help.signatures[help.active_signature].label;

        assert!(
            label.starts_with(start),
            "{cursor}: {start:?}, got {label:?}"
        );
    }
}

#[test]
fn completion_details_are_the_plain_signature() {
    let text = format!("{PROGRAM}\nlater :: () {{ sh }}\n");
    let (mut server, main) = Setup::stdlib().open(&text);
    let list = server.completion(&main, "{ sh|");

    for label in ["shown", "shared"] {
        assert_eq!(list.item(label).detail, "(a: int) -> int", "{label}");
    }
}

#[test]
fn outline_details_show_the_scope_directive() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    // The scope directives are sections of the outline that hold the declarations after them.
    fn flat(list: &[Symbol]) -> Vec<&Symbol> {
        list.iter()
            .flat_map(|s| std::iter::once(s).chain(flat(&s.children)))
            .collect()
    }

    let symbols = server.document_symbols(&main);

    for (name, start) in [
        ("shown", "#scope_export shown :: "),
        ("shared", "#scope_module shared :: "),
        ("hidden", "#scope_file hidden :: "),
        ("main", "#scope_file main :: "),
        ("local", "local :: "),
    ] {
        let detail = &flat(&symbols)
            .into_iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .detail;

        assert!(
            detail.starts_with(start),
            "{name}: {start:?}, got {detail:?}"
        );
    }
}
