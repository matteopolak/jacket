//! A bare member name where an enum is expected (`c: Cursor = IBEAM;`) is a use of that member:
//! hover shows it and go to definition lands on its declaration.
use test_support::lsp::{at, open, uri};

const PROGRAM: &str = "Cursor :: enum u8 {
    ARROW;
    IBEAM;
}

take :: (c: Cursor) {}

main :: () {
    c: Cursor = IBEAM;
    take(ARROW);
    if c == IBEAM {}
}
";

fn line_of(text: &str, needle: &str) -> u32 {
    let at = text.find(needle).unwrap_or_else(|| panic!("no {needle:?}"));

    text[..at].matches('\n').count() as u32
}

#[test]
fn definition_of_a_bare_member_is_the_enum_member() {
    let s = open(PROGRAM);

    for (site, declared) in [
        ("IBEAM;\n    take", "    IBEAM;"),
        ("ARROW);", "    ARROW;"),
        ("IBEAM {}", "    IBEAM;"),
    ] {
        let found = s.definition(&uri(), at(PROGRAM, site)).unwrap();

        assert_eq!(found.len(), 1, "{site}: {found:?}");
        assert_eq!(
            found[0].range.start.line,
            line_of(PROGRAM, declared),
            "{site}"
        );
    }
}

#[test]
fn hover_on_a_bare_member_names_the_enum_member() {
    let s = open(PROGRAM);

    for site in ["IBEAM;\n    take", "ARROW);", "IBEAM {}"] {
        let text = s
            .hover(&uri(), at(PROGRAM, site))
            .unwrap()
            .unwrap_or_else(|| panic!("no hover at {site}"))
            .contents
            .value;

        assert!(text.contains("Cursor"), "{site}: {text}");
        assert!(text.contains(&site[..5]), "{site}: {text}");
    }
}
