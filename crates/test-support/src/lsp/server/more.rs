//! Requests whose answers have no type of their own, and what the server said unasked.

use jai_language_server::{Position, Range};
use serde_json::{Value, json};

use super::answers::{location, text_edit};
use super::{Cursor, Doc, Edit, Location, Server, array, at, from, string};
use crate::lsp::settle;

/// One inlay hint, with all a client reads of it.
#[derive(Debug)]
pub struct Hint {
    pub position: Position,
    pub label: String,
    /// `InlayHintKind` on the wire: 1 a type, 2 a parameter.
    pub kind: Option<u8>,
    pub padding_left: bool,
    pub padding_right: bool,
    /// The edit accepting it makes.
    pub edit: Option<Edit>,
}

impl Server {
    /// What the server answered `initialize` with: its `capabilities`.
    #[must_use]
    pub fn server_capabilities(&self) -> &Value {
        &self.initialized_with["capabilities"]
    }

    /// The requests and notifications the server sent since it answered `initialize`, or since
    /// the last call.
    pub fn take_messages(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.messages)
    }

    /// Opens `name` with `text`, for a document the server may refuse, which it says with
    /// errors that would otherwise fail the test. Returns what it sent.
    pub fn try_open(&mut self, name: &str, text: &str) -> Vec<Value> {
        let uri = self.uri(name);
        let message = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": uri, "languageId": "jai", "version": 1, "text": text,
            } },
        });

        self.session
            .handle_json(&message.to_string())
            .unwrap_or_else(|error| panic!("{error}"))
            .iter()
            .map(|reply| serde_json::from_str(reply).expect("JSON from the server"))
            .collect()
    }

    /// Does the queued background work, and nothing else.
    pub fn background(&mut self) {
        let messages = settle::background(&mut self.session);

        self.receive(messages.iter().map(Value::to_string).collect());
    }

    /// Runs `command` (`workspace/executeCommand`) with the arguments a lens or action gave.
    #[track_caller]
    pub fn execute(&mut self, command: &str, arguments: &Value) -> Value {
        self.request(
            "workspace/executeCommand",
            json!({ "command": command, "arguments": arguments }),
        )
    }

    /// The generated text `uri` names (`jai/source`), `null` for one that names none.
    #[track_caller]
    pub fn generated_source(&mut self, uri: &str) -> Value {
        self.request("jai/source", json!({ "uri": uri }))
    }

    /// The whole report of a pull of `doc`, with its `relatedDocuments`.
    #[track_caller]
    pub fn diagnostic_report(&mut self, doc: &Doc) -> Value {
        self.request(
            "textDocument/diagnostic",
            json!({ "textDocument": { "uri": doc.uri } }),
        )
    }

    /// The published diagnostics of `doc` as sent, for what [`super::Diagnostic`] doesn't hold.
    #[track_caller]
    pub fn published_wire(&mut self, doc: &Doc) -> Vec<Value> {
        let _ = self.diagnostics(doc);

        array(&self.published[&doc.uri]).to_vec()
    }

    /// The inlay hints of the whole of `doc`.
    #[track_caller]
    pub fn hints(&mut self, doc: &Doc) -> Vec<Hint> {
        let range = Range {
            start: crate::lsp::position(&doc.text, 0),
            end: crate::lsp::position(&doc.text, doc.text.len()),
        };
        let result = self.request(
            "textDocument/inlayHint",
            json!({ "textDocument": { "uri": doc.uri }, "range": range }),
        );

        array(&result)
            .iter()
            .map(|hint| Hint {
                position: from(&hint["position"]),
                label: string(&hint["label"]),
                kind: hint["kind"].as_u64().map(|kind| kind as u8),
                padding_left: hint["paddingLeft"] == true,
                padding_right: hint["paddingRight"] == true,
                edit: hint["textEdits"].get(0).map(text_edit),
            })
            .collect()
    }

    /// Where the type of what is at `cursor` is declared.
    #[track_caller]
    pub fn type_definition(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/typeDefinition", at(doc, position));

        array(&result).iter().map(location).collect()
    }

    /// The first line of each folding range of `doc`.
    #[track_caller]
    pub fn folding_start_lines(&mut self, doc: &Doc) -> Vec<u32> {
        let result = self.request(
            "textDocument/foldingRange",
            json!({ "textDocument": { "uri": doc.uri } }),
        );

        array(&result)
            .iter()
            .map(|fold| from(&fold["startLine"]))
            .collect()
    }
}
