//! A polymorphic procedure nothing calls is hovered as in a fresh session after a declaration
//! beside it is taken out in place.
use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{open_file, position, project};

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

const POLYMORPH: &str = "#import \"Basic\";\n\
    zzz :: () -> s64 { return 1; }\n\
    identity :: (x: $T, y: $U) -> T { return x; }\n\
    main :: () {\n    print(\"%\\n\", 1);\n}\n";

#[test]
fn a_polymorphic_procedure_nothing_calls_is_hovered_after_a_declaration_is_taken_out() {
    let dir = project("sketch-delete", &[("main.jai", POLYMORPH)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    // The first edit may still compile the program the file belongs to.
    replace(&mut s, &uri, 2, &POLYMORPH.replace("return 1", "return 2"));
    let _ = s.diagnostics(&uri);

    let compiled = s.compile_counts().0;
    let without = POLYMORPH.replace("zzz :: () -> s64 { return 1; }\n", "");

    replace(&mut s, &uri, 3, &without);

    let at = position(&without, without.find("identity").unwrap());
    let fresh_dir = project("sketch-delete-fresh", &[("main.jai", &without)]);
    let (fresh, fresh_uri, _) = open_file(&fresh_dir, "main.jai");

    assert_eq!(
        format!("{:?}", s.hover(&uri, at).unwrap()),
        format!("{:?}", fresh.hover(&fresh_uri, at).unwrap()),
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the declaration was taken out in place"
    );
}
