//! Taking out the last use of a polymorphic instance retracts the instance in the kept compile:
//! its facts go, and the procedure is sketched again when nothing instantiates it, as a fresh
//! session leaves it. Every answer matches a session opened on the same text.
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

/// What hover and definition say at the start of every word of `text`.
fn answers(s: &Session, uri: &DocumentUri, text: &str) -> Vec<String> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();

    (0..bytes.len())
        .filter(|&i| word(bytes[i]) && (i == 0 || !word(bytes[i - 1])))
        .map(|i| {
            // One character in, so that a cursor at the edge of a pasted declaration is not
            // between two parts of the compile.
            let inside = i + usize::from(bytes.get(i + 1).is_some_and(|&b| word(b)));
            let at = position(text, inside);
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

/// What a session opened on `text` says, to compare an edited one with.
fn fresh(name: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let dir = project(name, &[("main.jai", text)]);
    let (s, uri, _) = open_file(&dir, "main.jai");

    (check_errors(&s, &uri), answers(&s, &uri, text))
}

/// Edits a session opened on `texts[0]` into each of the others in turn, and checks that every
/// answer is a fresh session's and no program was compiled again.
fn edits_agree_with_a_fresh_session(name: &str, texts: &[String]) {
    let dir = project(name, &[("main.jai", &texts[0])]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(
        check_errors(&s, &uri),
        fresh(&format!("{name}-open"), &texts[0]).0
    );

    // The first edit may still compile the program the file belongs to.
    let texts: Vec<String> = texts
        .iter()
        .map(|t| t.replacen("return y;", "return (y);", 1))
        .collect();

    replace(&mut s, &uri, 2, &texts[0]);
    let _ = check_errors(&s, &uri);

    let compiled = s.compile_counts().0;

    for (n, text) in texts.iter().enumerate().skip(1) {
        replace(&mut s, &uri, 2 + n as i32, text);

        let (errors, hovers) = fresh(&format!("{name}-{n}"), text);

        assert_eq!(check_errors(&s, &uri), errors, "edit {n}");
        let found = answers(&s, &uri, text);
        let differing: Vec<_> = found
            .iter()
            .zip(&hovers)
            .filter(|(a, b)| a != b)
            .map(|(a, b)| {
                format!(
                    "{}\n  fresh {}",
                    &a[..a.len().min(200)],
                    &b[..b.len().min(200)]
                )
            })
            .collect();

        assert!(
            differing.is_empty() && found.len() == hovers.len(),
            "edit {n}: {differing:#?}"
        );
    }

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(
        s.compile_work().fallbacks.total(),
        0,
        "{:?}",
        s.compile_work().fallbacks
    );
}

const PRELUDE: &str = "#import \"Basic\";\n\
    ident :: (x: $T) -> T {\n    y := x;\n    return y;\n}\n";

const USER: &str = "user :: () -> s64 {\n    return ident(5);\n}\n";

#[test]
fn an_instance_another_call_still_makes_stays_when_the_only_other_use_goes() {
    let main = "main :: () {\n    print(\"%\\n\", ident(2.5));\n}\n";
    let with = format!("{PRELUDE}{USER}{main}");
    let without = format!("{PRELUDE}{main}");

    edits_agree_with_a_fresh_session("drops-use-other-instance", &[with.clone(), without, with]);
}

#[test]
fn a_polymorphic_procedure_nothing_calls_any_more_is_sketched_as_in_a_fresh_session() {
    let main = "main :: () {\n    print(\"%\\n\", 1);\n}\n";
    let with = format!("{PRELUDE}{USER}{main}");
    let without = format!("{PRELUDE}{main}");

    edits_agree_with_a_fresh_session("drops-use-sketch", &[with.clone(), without, with]);
}

#[test]
fn the_instances_only_a_dropped_instance_used_go_with_it() {
    let prelude = "#import \"Basic\";\n\
        inner :: (x: $U) -> U {\n    z := x;\n    return z;\n}\n\
        outer :: (x: $T) -> T {\n    y := inner(x);\n    return y;\n}\n";
    let user = "user :: () -> s64 {\n    return outer(5);\n}\n";
    let main = "main :: () {\n    print(\"%\\n\", 1);\n}\n";
    let with = format!("{prelude}{user}{main}");
    let without = format!("{prelude}{main}");

    edits_agree_with_a_fresh_session("drops-use-chain", &[with.clone(), without, with]);
}

#[test]
fn taking_the_last_call_of_an_instance_out_of_a_body_drops_it_in_place() {
    let main = "main :: () {\n    print(\"%\\n\", 1);\n}\n";
    let with = format!("{PRELUDE}{USER}{main}");
    let without = with.replace("return ident(5);", "return 5;");

    // Body edits: the caller's body is checked again, and what it no longer calls is dropped.
    edits_agree_with_a_fresh_session("drops-use-body", &[with.clone(), without, with]);
}
