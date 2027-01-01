//! Completion at a member name that already stands in the code offers what the receiver has,
//! whatever the receiver is: a `Code` value, or a constant field of a dynamically specialized
//! type.
use test_support::lsp::server::{Change, Server, Setup};
use test_support::lsp::{repo_path, stdlib};

#[test]
fn a_code_value_offers_its_type() {
    let (mut server, main) = Setup::stdlib().open(
        "run :: ($body: Code) -> body.type #expand {
    #if body.type == void { #insert body; } else { return #insert body; }
}
main :: () { run(#code 1); }
",
    );

    server
        .completion(&main, "#if body.|type")
        .check(&["type"], &[]);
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
    #assert M.shape.count == 1;
}
";
    let (mut server, main) = Setup::stdlib().open(source);
    let list = server.completion(&main, "M.shape.|count");
    let mut labels = list.labels();

    labels.sort_unstable();
    // `M.shape` is an array view: its members, not `Grid`'s.
    assert_eq!(labels, ["count", "data"]);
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
    let broken = CALLS.replace("FIELD", "__missing_field");
    let mut server = Setup::stdlib().start();
    let path = stdlib().join("Extensions/Grpc/scratch_test.jai");
    let mut doc = server.open(path.to_str().unwrap(), &broken);
    let _ = server.definition(&doc, "RESOURCE_EXHAUSTED");

    server.change(
        &mut doc,
        &[Change {
            marked: "__missing_field",
            new: "path",
        }],
    );

    let found = server.definition(&doc, "RESOURCE_EXHAUSTED");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].uri.ends_with("Grpc/status.jai"), "{found:?}");
}

/// Completing inside a struct literal leaves what definition answers elsewhere alone, in a test
/// program of a library (the compile of the text with the placeholder is a new one there).
#[test]
fn completing_in_a_struct_literal_keeps_the_definitions() {
    let source = CALLS.replace("FIELD", "path");
    let mut server = Setup::stdlib().start();
    let path = stdlib().join("Extensions/Grpc/tests/scratch_test.jai");
    let doc = server.open(path.to_str().unwrap(), &source);
    let before = server.definition(&doc, "RESOURCE_EXHAUSTED");

    assert_eq!(before.len(), 1, "{before:?}");

    server.completion(&doc, ".{ |path").check(&["path"], &[]);
    assert_eq!(server.definition(&doc, "RESOURCE_EXHAUSTED"), before);
}

/// A note's readers are the same after a completion inside a struct literal, which checks a
/// trial text of the call the literal is in.
#[test]
fn note_readers_survive_a_completion_in_a_struct_literal() {
    let path = repo_path("stdlib/Extensions/Json/tests/typed.jai");
    let source = std::fs::read_to_string(&path).unwrap();
    let mut server = Setup::stdlib().start();
    let doc = server.open(path.to_str().unwrap(), &source);
    let readers = |server: &mut Server| -> Vec<String> {
        let mut found: Vec<String> = server
            .definition(&doc, "@Json(rename_all=\"UPPERCASE\")")
            .iter()
            .map(|l| format!("{}:{}", l.uri, l.range.start.line))
            .collect();

        found.sort();
        found
    };
    let before = readers(&mut server);

    assert!(
        before.iter().any(|r| r.contains("derive-notes/notes.jai")),
        "{before:?}"
    );

    server.completion(&doc, "Upper.{|}");

    assert_eq!(readers(&mut server), before);
}
