//! A declaration edit is made in the kept compile when bodies failed to check, and when the
//! declaration it takes out is used: the bodies that name it are checked again, nothing else is.
//! Every answer matches a session opened on the same text.
use jai_language_server::{DiagnosticCode, DocumentUri, Session, Stage, TextChange};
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

fn check_errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics_at(uri, Stage::Compile)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect()
}

/// What a session opened on `text` says, to compare an edited one with.
fn fresh_errors(name: &str, text: &str) -> Vec<String> {
    let dir = project(name, &[("main.jai", text)]);
    let (s, uri, _) = open_file(&dir, "main.jai");

    check_errors(&s, &uri)
}

/// Opens `text`, makes one edit that is checked as a whole (the first edit may compile the
/// program the file belongs to), and returns the session with the compiles so far.
fn opened(name: &str, text: &str, from: &str, to: &str) -> (Session, DocumentUri, String, usize) {
    let dir = project(name, &[("main.jai", text)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let _ = check_errors(&s, &uri);
    let mended = text.replacen(from, to, 1);

    replace(&mut s, &uri, 2, &mended);
    let _ = check_errors(&s, &uri);

    let compiled = s.compile_counts().0;

    (s, uri, mended, compiled)
}

const BROKEN_AFTER_ITS_FIRST_STATEMENT: &str = "#import \"Basic\";\n\
    twice :: (a: s64) -> s64 { return a * 2; }\n\
    broken :: () -> s64 {\n    x := nowhere(twice(1));\n    return x;\n}\n\
    main :: () {\n    print(\"%\\n\", twice(21));\n}\n";

#[test]
fn a_declaration_a_failed_body_names_after_its_failure_is_replaced_in_place() {
    let (mut s, uri, text, compiled) = opened(
        "beside-failure",
        BROKEN_AFTER_ITS_FIRST_STATEMENT,
        "a * 2",
        "a * 3",
    );
    // `broken` stopped at `nowhere`; `twice`, an argument of that call, was never looked up.
    let narrowed = text.replace(
        "(a: s64) -> s64 { return a * 3",
        "(a: s32) -> s64 { return a * 3",
    );

    replace(&mut s, &uri, 3, &narrowed);

    let found = check_errors(&s, &uri);

    assert_eq!(found, fresh_errors("beside-failure-fresh", &narrowed));
    assert!(found.iter().any(|m| m.contains("nowhere")), "{found:?}");
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(s.compile_work().fallbacks.total(), 0);

    // The name the body failed on comes to exist: the body checks to the end.
    let declared = format!("{narrowed}nowhere :: (n: s64) -> s64 {{ return n; }}\n");

    replace(&mut s, &uri, 4, &declared);
    assert_eq!(
        check_errors(&s, &uri),
        fresh_errors("beside-failure-declared", &declared)
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}

const BAD_SIGNATURE: &str = "#import \"Basic\";\n\
    twice :: (a: s64) -> s64 { return a * 2; }\n\
    bad :: (a: Missing) -> s64 { return twice(a); }\n\
    main :: () {\n    print(\"%\\n\", twice(21));\n}\n";

#[test]
fn a_declaration_a_procedure_with_a_bad_signature_names_is_replaced_in_place() {
    let (mut s, uri, text, compiled) = opened("bad-signature", BAD_SIGNATURE, "a * 2", "a * 3");
    let narrowed = text.replace(
        "(a: s64) -> s64 { return a * 3",
        "(a: s32) -> s64 { return a * 3",
    );

    replace(&mut s, &uri, 3, &narrowed);
    assert_eq!(
        check_errors(&s, &uri),
        fresh_errors("bad-signature-fresh", &narrowed)
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );

    // The type the signature lacked is declared: the body is checked, against the new `twice`.
    let declared = format!("{narrowed}Missing :: s32;\n");

    replace(&mut s, &uri, 4, &declared);
    assert_eq!(
        check_errors(&s, &uri),
        fresh_errors("bad-signature-declared", &declared)
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(s.compile_work().fallbacks.total(), 0);
}

/// What hover and definition say at the start of every word of `text`.
fn answers(s: &Session, uri: &DocumentUri, text: &str) -> Vec<String> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();

    (0..bytes.len())
        .filter(|&i| word(bytes[i]) && (i == 0 || !word(bytes[i - 1])))
        .map(|i| {
            let at = position(text, i);
            let hover = s.hover(uri, at).unwrap().map(|h| h.contents.value);
            let defs: Vec<_> = s
                .definition(uri, at)
                .unwrap()
                .into_iter()
                .map(|l| format!("{}:{}", l.range.start.line, l.range.start.character))
                .collect();

            format!("{at:?}: {hover:?} {defs:?}")
        })
        .collect()
}

fn fresh_answers(name: &str, text: &str) -> Vec<String> {
    let dir = project(name, &[("main.jai", text)]);
    let (s, uri, _) = open_file(&dir, "main.jai");

    let _ = check_errors(&s, &uri);

    answers(&s, &uri, text)
}

#[test]
fn a_procedure_whose_signature_resolves_once_its_type_is_declared_answers_as_in_a_fresh_session() {
    let (mut s, uri, text, compiled) =
        opened("bad-signature-answers", BAD_SIGNATURE, "a * 2", "a * 3");

    // The type the signature lacked is declared, then replaced by another that the body still
    // accepts, then by one it does not.
    let steps = [
        format!("{text}Missing :: s32;\n"),
        format!("{text}Missing :: s64;\n"),
        format!("{text}Missing :: float;\n"),
        format!("{text}Missing :: s32;\n"),
    ];

    for (n, step) in steps.iter().enumerate() {
        replace(&mut s, &uri, 3 + n as i32, step);

        let fresh = fresh_errors(&format!("bad-signature-answers-{n}"), step);

        assert_eq!(check_errors(&s, &uri), fresh, "step {n}");
        assert_eq!(
            answers(&s, &uri, step),
            fresh_answers(&format!("bad-signature-answers-hover-{n}"), step),
            "step {n}"
        );
    }

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}

#[test]
fn the_help_of_the_first_errors_is_the_same_after_an_edit_in_place_as_in_a_fresh_session() {
    // More errors than get help, the first procedure's among them: an edit that replaces it
    // finds its error after the others, which must not take its help away.
    let mut text = String::from(
        "#import \"Basic\";\ntarget :: (a: s64) -> s64 { return a; }\nfirst :: () {\n    target(1);\n    trim(\"first\");\n}\n",
    );

    for n in 0..60 {
        text.push_str(&format!("other_{n} :: () {{\n    trim(\"{n}\");\n}}\n"));
    }

    text.push_str("main :: () {\n    first();\n}\n");

    let (mut s, uri, text, compiled) = opened("help-order", &text, "a; }", "a + 1; }");
    let edited = text.replace("trim(\"first\")", "trim(\"again\")");

    replace(&mut s, &uri, 3, &edited);
    assert_eq!(
        check_errors(&s, &uri),
        fresh_errors("help-order-fresh", &edited)
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}
