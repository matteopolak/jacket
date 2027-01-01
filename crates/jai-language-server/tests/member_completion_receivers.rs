//! Completion at a member name that already stands in the code offers what the receiver has,
//! whatever the receiver is: a `Code` value, or a constant field of a dynamically specialized
//! type.
use test_support::lsp::{cursor, open, uri};

fn labels(source: &str) -> Vec<String> {
    let (text, at) = cursor(source);
    let session = open(&text);

    session
        .completion(&uri(), at)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.label)
        .collect()
}

#[test]
fn a_code_value_offers_its_type() {
    let l = labels(
        "run :: ($body: Code) -> body.type #expand {
    #if body.|type == void { #insert body; } else { return #insert body; }
}
main :: () { run(#code 1); }
",
    );

    assert!(l.contains(&"type".to_string()), "{l:?}");
}

#[test]
fn a_constant_field_of_a_specialized_type_offers_its_own_members() {
    let source = "#import \"Basic\";
Grid :: struct(shape: [] s64, tag: string = \"\") {
    data: [8] s64;
}
make :: ($rank: s64) -> $RET #modify {
    RET = #dynamic_specialize Grid(shape = .[rank]);
    return true;
} {
    result: RET;
    return result;
}
main :: () {
    m := make(4);
    M :: type_of(m);
    #assert M.shape.|count == 1;
}
";
    let l = labels(source);

    let mut l = l;

    l.sort();
    // `M.shape` is an array view: its members, not `Grid`'s.
    assert_eq!(l, ["count", "data"]);
}

const CALLS: &str = "G :: #import \"Extensions/Grpc\";
exercise :: () {
    channel: G.Channel;
    for path: string.[\"/zero\"] {
        call, opened := G.open_call(*channel, .{ FIELD = path }, .{ max_message = 16 });
        expected := ifx path == \"/large\" then G.Status_Code.RESOURCE_EXHAUSTED else G.Status_Code.INTERNAL;
    }
}
main :: () { exercise(); }
";

/// Go to definition of an enum member of another module, in a body that first failed to check and
/// was then edited into the working text.
#[test]
fn an_enum_member_declared_during_a_probe_still_has_its_definition() {
    use jai_language_server::{Range, TextChange};

    let broken = CALLS.replace("FIELD", "__missing_field");
    let mut session = test_support::lsp::session();
    let uri = test_support::lsp::uri_of(
        &test_support::lsp::stdlib().join("Extensions/Grpc/scratch_test.jai"),
    );

    session.open(uri.clone(), 1, broken.clone()).unwrap();

    let at = test_support::lsp::position(&broken, broken.find("RESOURCE_EXHAUSTED").unwrap());
    let word = broken.find("__missing_field").unwrap();
    let range = Range {
        start: test_support::lsp::position(&broken, word),
        end: test_support::lsp::position(&broken, word + "__missing_field".len()),
    };
    let _ = session.definition(&uri, at);

    session
        .change(
            &uri,
            2,
            &[TextChange {
                range: Some(range),
                range_length: None,
                text: "path".into(),
            }],
        )
        .unwrap();

    let found = session.definition(&uri, at).unwrap();

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].uri.ends_with("Grpc/status.jai"), "{found:?}");
}

/// Completing inside a struct literal leaves what definition answers elsewhere alone, in a test
/// program of a library (the compile of the text with the placeholder is a new one there).
#[test]
fn completing_in_a_struct_literal_keeps_the_definitions() {
    let source = CALLS.replace("FIELD", "path");
    let mut session = test_support::lsp::session();
    let uri = test_support::lsp::uri_of(
        &test_support::lsp::stdlib().join("Extensions/Grpc/tests/scratch_test.jai"),
    );

    session.open(uri.clone(), 1, source.clone()).unwrap();

    let at = test_support::lsp::position(&source, source.find("RESOURCE_EXHAUSTED").unwrap());
    let before = session.definition(&uri, at).unwrap();

    assert_eq!(before.len(), 1, "{before:?}");

    let inside = test_support::lsp::position(&source, source.find(".{ path").unwrap() + 3);
    let completed = session.completion(&uri, inside).unwrap();

    assert!(completed.items.iter().any(|i| i.label == "path"));
    assert_eq!(session.definition(&uri, at).unwrap(), before);
}

/// A note's readers are the same after a completion inside a struct literal, which checks a
/// trial text of the call the literal is in.
#[test]
fn note_readers_survive_a_completion_in_a_struct_literal() {
    let path = test_support::lsp::repo_path("stdlib/Extensions/Json/tests/typed.jai");
    let source = std::fs::read_to_string(&path).unwrap();
    let mut session = test_support::lsp::session();
    let uri = test_support::lsp::uri_of(&path);

    session.open(uri.clone(), 1, source.clone()).unwrap();

    let note = source.find("@json(rename_all=UPPERCASE)").unwrap();
    let note = test_support::lsp::position(&source, note);
    let readers = |s: &jai_language_server::Session| -> Vec<String> {
        let mut found: Vec<String> = s
            .definition(&uri, note)
            .unwrap()
            .iter()
            .map(|l| format!("{}:{}", l.uri, l.range.start.line))
            .collect();

        found.sort();
        found
    };
    let before = readers(&session);

    assert!(
        before.iter().any(|r| r.contains("derive-notes/notes.jai")),
        "{before:?}"
    );

    let literal = source.find("Upper.{}").unwrap() + "Upper.{".len();

    session
        .completion(&uri, test_support::lsp::position(&source, literal))
        .unwrap();

    assert_eq!(readers(&session), before);
}
