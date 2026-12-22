//! What the editor holds, and what is on disk, is what a program is checked against after
//! files are closed, opened again or changed on disk.
use jai_language_server::{DiagnosticSeverity, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{project, session, uri_of};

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

/// How many errors the compile finds in `uri`.
fn errors(s: &Session, uri: &DocumentUri) -> usize {
    s.diagnostics_at(uri, Stage::Compile)
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .count()
}

const MAIN: &str =
    "#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { x := from_a(); y := from_b(); }\n";

const A: &str = "from_a :: () -> int { return 1; }\n";
const B: &str = "from_b :: () -> int { return 2; }\n";
const RENAMED: &str = "from_c :: () -> int { return 2; }\n";

#[test]
fn a_file_closed_unsaved_and_opened_again_still_reaches_its_program() {
    let dir = project(
        "reopen-unsaved",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let (um, ub) = (uri_of(&dir.join("main.jai")), uri_of(&dir.join("b.jai")));
    let mut s = session();

    s.open(um.clone(), 1, MAIN.into()).unwrap();
    assert_eq!(errors(&s, &um), 0);
    s.open(ub.clone(), 1, B.into()).unwrap();
    replace(&mut s, &ub, 2, RENAMED);
    assert_eq!(errors(&s, &um), 1);
    s.close(&ub).unwrap();
    assert_eq!(errors(&s, &um), 0);
    s.open(ub.clone(), 1, B.into()).unwrap();
    assert_eq!(errors(&s, &um), 0);
    replace(&mut s, &ub, 2, RENAMED);
    assert_eq!(errors(&s, &um), 1);
}

#[test]
fn a_closed_file_put_back_to_its_last_good_text_loses_the_error() {
    let dir = project(
        "revert-on-disk",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let um = uri_of(&dir.join("main.jai"));
    let b = dir.join("b.jai");
    let mut s = session();

    s.open(um.clone(), 1, MAIN.into()).unwrap();
    assert_eq!(errors(&s, &um), 0);

    for _ in 0..2 {
        std::fs::write(&b, RENAMED).unwrap();
        s.saved_file_changed(&b, false);
        assert_eq!(errors(&s, &um), 1);
        std::fs::write(&b, B).unwrap();
        s.saved_file_changed(&b, false);
        assert_eq!(errors(&s, &um), 0);
    }
}
