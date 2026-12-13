//! `.` where an enum value is expected lists the enum's members on every request the editor
//! makes while the dot is typed and clicked back to: the completion on the dot, Ctrl+Space
//! after the editor checked the text with the dot, and again with letters typed.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{file_uri, lean_environment};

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

struct Editor {
    json: JsonSession,
    uri: String,
    version: i64,
    next: i64,
}

impl Editor {
    fn open() -> Self {
        let mut editor = Self::open_cold();

        editor.settle();
        editor
    }

    /// Opened, with nothing compiled yet.
    fn open_cold() -> Self {
        let mut json = JsonSession::with_environment(Limits::default(), lean_environment());

        json.defer_compiles(true);
        let uri = file_uri("/enum_dot/main.jai").as_str().to_string();
        let mut editor = Editor {
            json,
            uri,
            version: 1,
            next: 1,
        };

        editor.send(
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"completion": {"contextSupport": true}}}}}),
        );
        editor.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
        editor.send(
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": editor.uri, "languageId": "jai", "version": 1, "text": GOOD}}}),
        );
        editor
    }

    fn send(&mut self, message: Value) -> Vec<Value> {
        self.json
            .handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    }

    /// What the editor's loop does when the input pauses: the checks of the open files, then
    /// the compile a request left to make.
    fn settle(&mut self) {
        let _ = self.json.flush_publications();
        let _ = self.json.warm_pending();
    }

    fn edit(&mut self, from: u32, to: u32, text: &str) {
        self.version += 1;
        let version = self.version;

        self.send(
            json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": self.uri, "version": version},
            "contentChanges": [{
                "range": {"start": {"line": LINE, "character": from},
                          "end": {"line": LINE, "character": to}},
                "text": text,
            }]}}),
        );
    }

    fn complete(&mut self, character: u32, context: Value) -> Vec<String> {
        self.next += 1;
        let id = self.next;
        let answers = self.send(
            json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/completion",
            "params": {"textDocument": {"uri": self.uri},
                       "position": {"line": LINE, "character": character},
                       "context": context}}),
        );
        let reply = answers.iter().find(|m| m["id"] == id).unwrap();
        let mut labels: Vec<String> = reply["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["label"].as_str().unwrap().to_string())
            .collect();

        labels.sort();
        labels
    }
}

#[test]
fn ctrl_space_after_the_dot_was_typed_and_checked_lists_the_members() {
    let mut editor = Editor::open();
    let trigger = json!({"triggerKind": 2, "triggerCharacter": "."});
    let invoked = json!({"triggerKind": 1});

    // The member deleted with its dot, then the dot typed again.
    editor.edit(DOT, DOT + 4, "");
    editor.edit(DOT, DOT, ".");
    assert_eq!(editor.complete(DOT + 1, trigger), ["BLUE", "GREEN", "RED"]);

    // The editor checks the text with the dot; the cursor is clicked away and back.
    editor.settle();
    assert_eq!(
        editor.complete(DOT + 1, invoked.clone()),
        ["BLUE", "GREEN", "RED"]
    );

    // Letters typed after it, checked again.
    editor.edit(DOT + 1, DOT + 1, "GRE");
    editor.settle();
    assert_eq!(editor.complete(DOT + 4, invoked), ["GREEN"]);
}

#[test]
fn the_first_request_after_opening_waits_for_the_first_compile() {
    let mut editor = Editor::open_cold();

    assert_eq!(
        editor.complete(DOT + 1, json!({"triggerKind": 1})),
        ["BLUE", "GREEN", "RED"]
    );
}
