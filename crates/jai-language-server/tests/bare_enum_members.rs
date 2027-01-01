//! A bare member name where an enum is expected (`c: Cursor = IBEAM;`) is a use of that member:
//! hover shows it and go to definition lands on its declaration.
use test_support::lsp::server::{Expect::*, Setup};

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

#[test]
fn definition_of_a_bare_member_is_the_enum_member() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    for (site, declared) in [
        ("IBEAM;\n    take", "    IBEAM;\n}"),
        ("ARROW);", "    ARROW;"),
        ("IBEAM {}", "    IBEAM;\n}"),
    ] {
        let found = server.definition(&main, site);

        assert_eq!(found.len(), 1, "{site}: {found:?}\n{PROGRAM}");
        assert_eq!(
            found[0].range.start.line,
            main.position(declared).line,
            "{site}\n{PROGRAM}"
        );
    }
}

#[test]
fn hover_on_a_bare_member_names_the_enum_member() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    for site in ["IBEAM;\n    take", "ARROW);", "IBEAM {}"] {
        server
            .hover(&main, site)
            .check(&[Has("Cursor"), Has(&site[..5])]);
    }
}
