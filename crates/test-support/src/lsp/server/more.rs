//! Requests whose answers have no type of their own, and what the server said unasked.

use std::rc::Rc;

use jai_language_server::{DependencySource, Position, Range};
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

    /// The ranges of `doc` that are edited together with what is at `cursor`.
    #[track_caller]
    pub fn linked_editing_ranges(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Range> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/linkedEditingRange", at(doc, position));

        if result.is_null() {
            return Vec::new();
        }

        array(&result["ranges"]).iter().map(from).collect()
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

    /// Each document the workspace's diagnostics report on, with its diagnostics. The server
    /// takes this from a client whose [`super::Setup::capabilities`] name
    /// `textDocument.diagnostic`.
    #[track_caller]
    pub fn workspace_reports(&mut self) -> Vec<(String, Vec<super::Diagnostic>)> {
        let result = self.request("workspace/diagnostic", json!({ "previousResultIds": [] }));

        array(&result["items"])
            .iter()
            .map(|report| {
                let found = array(&report["items"]);

                (
                    string(&report["uri"]),
                    found.iter().map(super::answers::diagnostic).collect(),
                )
            })
            .collect()
    }

    /// Which programs the server indexes (`jai/setIndexing`): `all`, `programs` or `open`.
    pub fn set_indexing(&mut self, indexing: &str) {
        self.notify("jai/setIndexing", json!({ "indexing": indexing }));
    }

    /// Does one step of background work if indexing is still pending, and says whether it was.
    /// Unlike [`Server::background`], nothing that waits behind indexing is done.
    pub fn index_step(&mut self) -> bool {
        let pending = self.session.indexing_pending();

        if pending {
            let messages = self.session.background_work().expect("background work");

            self.receive(messages);
        }

        pending
    }

    /// Does the transport's idle warm-up: reads what auto import offers.
    #[track_caller]
    pub fn warm_up(&mut self) {
        assert!(
            self.session.warm_up_unless_interrupted(),
            "the warm-up was interrupted"
        );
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

    /// Where go to declaration at `cursor` leads.
    #[track_caller]
    pub fn declaration(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/declaration", at(doc, position));

        array(&result).iter().map(location).collect()
    }

    /// Where go to implementation at `cursor` leads.
    #[track_caller]
    pub fn implementation(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/implementation", at(doc, position));

        array(&result).iter().map(location).collect()
    }

    /// Opens the document `uri` names, for one that is no file of the workspace.
    pub fn open_uri(&mut self, uri: &str, text: &str) -> Doc {
        self.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "jai", "version": 1, "text": text } }),
        );

        Doc {
            uri: uri.to_owned(),
            text: text.to_owned(),
            version: 1,
        }
    }

    /// `doc` was saved (`textDocument/didSave`).
    pub fn save(&mut self, doc: &Doc) {
        self.notify(
            "textDocument/didSave",
            json!({ "textDocument": { "uri": doc.uri } }),
        );
    }

    /// Where the server looks dependencies up, in place of git.
    pub fn set_dependency_source(&mut self, source: Rc<dyn DependencySource>) {
        self.session.set_dependency_source(source);
    }

    /// The edits formatting `doc` makes, or only `range` of it.
    #[track_caller]
    pub fn formatting(&mut self, doc: &Doc, range: Option<Range>) -> Vec<Edit> {
        let mut params = json!({
            "textDocument": { "uri": doc.uri },
            "options": { "tabSize": 2, "insertSpaces": false },
        });
        let method = match range {
            Some(range) => {
                params["range"] = json!(range);
                "textDocument/rangeFormatting"
            }
            None => "textDocument/formatting",
        };
        let result = self.request(method, params);

        array(&result).iter().map(text_edit).collect()
    }

    /// The edits made on typing `typed`, which left the cursor at `position`.
    #[track_caller]
    pub fn on_type_formatting(&mut self, doc: &Doc, position: Position, typed: &str) -> Vec<Edit> {
        let mut params = at(doc, position);

        params["ch"] = json!(typed);
        params["options"] = json!({ "tabSize": 4, "insertSpaces": true });

        let result = self.request("textDocument/onTypeFormatting", params);

        array(&result).iter().map(text_edit).collect()
    }

    /// What is published first for the edits waiting, which there must be: the compile's
    /// diagnostics of `doc`, with the lints of the text before where no edit touched them.
    #[track_caller]
    pub fn compiled_diagnostics(&mut self, doc: &Doc) -> Vec<super::Diagnostic> {
        assert!(
            self.session.publications_pending(),
            "no publication is waiting"
        );

        let messages = self
            .session
            .flush_publications_unless_interrupted()
            .expect("publications");

        self.receive(messages);
        self.diagnostics(doc)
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
