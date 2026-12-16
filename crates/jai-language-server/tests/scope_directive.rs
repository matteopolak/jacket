//! Hover, signature help, completion and the outline show the scope directive in front of a
//! top-level signature.
use test_support::lsp::{at, end_of, open, uri};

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

fn hover(s: &jai_language_server::Session, marker: &str) -> String {
    s.hover(&uri(), at(PROGRAM, marker))
        .unwrap()
        .expect("hover")
        .contents
        .value
}

#[test]
fn hover_shows_the_scope_directive() {
    let s = open(PROGRAM);

    assert!(hover(&s, "shown(1)").starts_with("#scope_export shown :: "));
    assert!(hover(&s, "shared(2)").starts_with("#scope_module shared :: "));
    assert!(hover(&s, "hidden(3)").starts_with("#scope_file hidden :: "));
}

#[test]
fn hover_on_a_local_procedure_shows_no_directive() {
    let s = open(PROGRAM);
    let text = hover(&s, "local(4)");

    assert!(text.starts_with("local :: "), "{text}");
}

#[test]
fn signature_help_shows_the_scope_directive() {
    let s = open(PROGRAM);
    let label = |marker: &str| {
        let help = s
            .signature_help(&uri(), end_of(PROGRAM, marker))
            .unwrap()
            .expect("signature help");

        help.signatures[help.active_signature].label.clone()
    };

    assert!(label("shown(").starts_with("#scope_export shown :: "));
    assert!(label("shared(").starts_with("#scope_module shared :: "));
    assert!(label("hidden(").starts_with("#scope_file hidden :: "));
    assert!(label("local(").starts_with("local :: "));
}

#[test]
fn completion_details_show_the_scope_directive() {
    let text = format!("{PROGRAM}\nlater :: () {{ sh }}\n");
    let s = open(&text);
    let list = s.completion(&uri(), end_of(&text, "{ sh")).unwrap();
    let detail = |label: &str| {
        list.items
            .iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("no {label}"))
            .detail
            .clone()
    };

    assert_eq!(detail("shown"), "#scope_export (a: int) -> int");
    assert_eq!(detail("shared"), "#scope_module (a: int) -> int");
}

#[test]
fn outline_details_show_the_scope_directive() {
    let s = open(PROGRAM);

    // The scope directives are sections of the outline that hold the declarations after them.
    fn flat(
        list: &[jai_language_server::DocumentSymbol],
    ) -> Vec<&jai_language_server::DocumentSymbol> {
        list.iter()
            .flat_map(|s| std::iter::once(s).chain(flat(&s.children)))
            .collect()
    }

    let symbols = s.document_symbols(&uri()).unwrap();
    let detail = |name: &str| {
        flat(&symbols)
            .into_iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .detail
            .clone()
    };

    assert!(detail("shown").starts_with("#scope_export shown :: "));
    assert!(detail("shared").starts_with("#scope_module shared :: "));
    assert!(detail("hidden").starts_with("#scope_file hidden :: "));
    assert!(detail("main").starts_with("#scope_file main :: "));
    assert!(detail("local").starts_with("local :: "));
}

#[test]
fn a_resolved_completion_item_gets_the_directive() {
    let text = format!("{PROGRAM}\nlater :: () {{ sh }}\n");
    let s = open(&text);
    let list = s.completion(&uri(), end_of(&text, "{ sh")).unwrap();
    let item = list.items.iter().find(|i| i.label == "shared").unwrap();
    let data = item.data.as_ref().expect("data");
    let bare = "(a: int) -> int";

    assert_eq!(
        s.completion_scoped_detail(data, bare).as_deref(),
        Some("#scope_module (a: int) -> int")
    );
    assert_eq!(s.completion_scoped_detail(data, &item.detail), None);
}
