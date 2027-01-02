//! `.` where an enum value is expected lists the enum's members on every request the editor
//! makes while the dot is typed and clicked back to: the completion on the dot, Ctrl+Space
//! after the editor checked the text with the dot, and again with letters typed.
use jai_language_server::Position;
use serde_json::{Value, json};
use test_support::lsp::server::{Change, Doc, Server, Setup};

const GOOD: &str = "\
Color :: enum { RED; GREEN; BLUE; }
main :: () {
    d: Color;
    if d == .RED {}
}
";

// `    if d == .RED {}`: the dot is at 12.
const LINE: u32 = 3;
const DOT: u32 = 12;

/// `GOOD` open in an editor that sends completion context, with nothing compiled yet.
fn open_cold() -> (Server, Doc) {
    Setup::lean()
        .defer_compiles()
        .publish_at_once()
        .capabilities(json!({"textDocument": {"completion": {"contextSupport": true}}}))
        .open(GOOD)
}

/// The sorted labels offered at `character` of the edited line.
fn complete(server: &mut Server, doc: &Doc, character: u32, context: Value) -> Vec<String> {
    let at = Position {
        line: LINE,
        character,
    };
    let reply = server
        .try_query(
            "textDocument/completion",
            doc,
            at,
            json!({ "context": context }),
        )
        .unwrap();
    let mut labels: Vec<String> = reply["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap().to_string())
        .collect();

    labels.sort();
    labels
}

#[test]
fn ctrl_space_after_the_dot_was_typed_and_checked_lists_the_members() {
    let (mut server, mut doc) = open_cold();
    let trigger = json!({"triggerKind": 2, "triggerCharacter": "."});
    let invoked = json!({"triggerKind": 1});

    server.settle();

    // The member deleted with its dot, then the dot typed again.
    server.change(
        &mut doc,
        &[Change {
            marked: "== |.RED| {}",
            new: "",
        }],
    );
    server.change(
        &mut doc,
        &[Change {
            marked: "== | {}",
            new: ".",
        }],
    );
    assert_eq!(
        complete(&mut server, &doc, DOT + 1, trigger),
        ["BLUE", "GREEN", "RED"]
    );

    // The editor checks the text with the dot; the cursor is clicked away and back.
    server.settle();
    assert_eq!(
        complete(&mut server, &doc, DOT + 1, invoked.clone()),
        ["BLUE", "GREEN", "RED"]
    );

    // Letters typed after it, checked again.
    server.change(
        &mut doc,
        &[Change {
            marked: "== .| {}",
            new: "GRE",
        }],
    );
    server.settle();
    assert_eq!(complete(&mut server, &doc, DOT + 4, invoked), ["GREEN"]);
}

#[test]
fn the_first_request_after_opening_waits_for_the_first_compile() {
    let (mut server, doc) = open_cold();

    assert_eq!(
        complete(&mut server, &doc, DOT + 1, json!({"triggerKind": 1})),
        ["BLUE", "GREEN", "RED"]
    );
}
