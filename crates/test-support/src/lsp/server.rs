//! A language server under test, driven only by protocol messages.
//!
//! ```ignore
//! let (mut server, main) = Setup::stdlib().open(PROGRAM);
//!
//! server.hover(&main, "copy(|b)").check(&[has("b: Bits"), lacks("return")]);
//! ```
//!
//! A query takes a [`Doc`], which only opening one returns. A cursor is a piece of the
//! document's text that occurs once, with `|` where the cursor goes (at its start without one).
//! A failed check shows the line, the cursor, what was expected and what was answered.
//! An error answer or an error the server logs fails the test at once.
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::PathBuf;

use jai_language_server::{JsonSession, Position, Range};
use serde_json::{Value, json};

use super::settle;
use crate::tmp::TempDir;

mod answers;
mod calls;
mod document;
mod more;
mod setup;

pub use answers::*;
pub use calls::{Call, CallItem};
pub use document::{Change, Cursor, Doc};
pub use more::Hint;
pub use setup::Setup;
use setup::merge;

/// Opens `before`, asks, replaces it with `after` and asks again, then asks a server that only
/// ever saw `after`: the two answers must be the same. Returns the answer.
#[track_caller]
pub fn edited_like_fresh<T: PartialEq + Debug>(
    setup: impl Fn() -> Setup,
    before: &str,
    after: &str,
    ask: impl Fn(&mut Server, &Doc) -> T,
) -> T {
    let (mut edited, mut doc) = setup().open(before);
    let _ = ask(&mut edited, &doc);

    edited.replace(&mut doc, after);
    let answered = ask(&mut edited, &doc);

    let (mut fresh, doc) = setup().open(after);
    let expected = ask(&mut fresh, &doc);

    assert_eq!(
        answered, expected,
        "edited (left) and freshly opened (right) differ\n--- before\n{before}\n--- after\n{after}"
    );
    expected
}

/// A running language server.
pub struct Server {
    pub(super) session: JsonSession,
    pub(super) root: PathBuf,
    pub(super) next_id: i64,
    pub(super) published: BTreeMap<String, Value>,
    pub(super) logs: Vec<String>,
    /// The answer to `initialize`.
    pub(super) initialized_with: Value,
    /// What the server sent unasked.
    pub(super) messages: Vec<Value>,
    /// Removed with the server.
    pub(super) _project: Option<TempDir>,
}

impl Server {
    /// Opens `name`, relative to the workspace, with `text`.
    pub fn open(&mut self, name: &str, text: &str) -> Doc {
        let path = self.root.join(name);
        let uri = super::uri_of(&path).as_str().to_owned();

        self.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "jai", "version": 1, "text": text } }),
        );

        Doc {
            uri,
            text: text.to_owned(),
            version: 1,
        }
    }

    /// Opens `name` of the workspace folder as it is on disk.
    #[track_caller]
    pub fn open_disk(&mut self, name: &str) -> Doc {
        let text = std::fs::read_to_string(self.root.join(name))
            .unwrap_or_else(|error| panic!("{name}: {error}"));

        self.open(name, &text)
    }

    /// Replaces the whole text of `doc`.
    pub fn replace(&mut self, doc: &mut Doc, text: &str) {
        doc.version += 1;
        text.clone_into(&mut doc.text);
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": doc.uri, "version": doc.version },
                "contentChanges": [{ "text": text }],
            }),
        );
    }

    /// Applies `changes` to `doc` in one notification, each to the text the one before left.
    #[track_caller]
    pub fn change(&mut self, doc: &mut Doc, changes: &[Change]) {
        let sent: Vec<Value> = changes
            .iter()
            .map(|change| {
                let span = change.span(&doc.text);
                let range = Range {
                    start: super::position(&doc.text, span.start),
                    end: super::position(&doc.text, span.end),
                };

                doc.text.replace_range(span, change.new);
                json!({ "range": range, "text": change.new })
            })
            .collect();

        doc.version += 1;
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": doc.uri, "version": doc.version },
                "contentChanges": sent,
            }),
        );
    }

    /// The hover at `cursor`, if there is one.
    #[track_caller]
    pub fn try_hover(&mut self, doc: &Doc, cursor: impl Cursor) -> Option<Hover> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/hover", at(doc, position));

        (!result.is_null()).then(|| Hover {
            text: string(&result["contents"]["value"]),
            kind: string(&result["contents"]["kind"]),
            range: from(&result["range"]),
            place: doc.show(position),
        })
    }

    /// The hover at `cursor`.
    #[track_caller]
    pub fn hover(&mut self, doc: &Doc, cursor: impl Cursor) -> Hover {
        let position = doc.position(cursor);

        self.try_hover(doc, position)
            .unwrap_or_else(|| panic!("no hover at {}", doc.show(position)))
    }

    /// Where go to definition at `cursor` leads: each target's name.
    #[track_caller]
    pub fn definition(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/definition", at(doc, position));

        array(&result).iter().map(location).collect()
    }

    /// The completion list at `cursor`.
    #[track_caller]
    pub fn completion(&mut self, doc: &Doc, cursor: impl Cursor) -> Completion {
        let position = doc.position(cursor);
        let result = self.request("textDocument/completion", at(doc, position));

        Completion {
            items: array(&result["items"]).iter().map(item).collect(),
            is_incomplete: result["isIncomplete"] == true,
            place: doc.show(position),
        }
    }

    /// `item` with the documentation `completionItem/resolve` reads for it.
    #[track_caller]
    pub fn resolve(&mut self, item_sent: &Item) -> Item {
        item(&self.request("completionItem/resolve", item_sent.sent.clone()))
    }

    /// The signature help at `cursor`, if there is any.
    #[track_caller]
    pub fn signature_help(&mut self, doc: &Doc, cursor: impl Cursor) -> Option<SignatureHelp> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/signatureHelp", at(doc, position));

        (!result.is_null()).then(|| signature_help(&result))
    }

    /// The semantic tokens of the whole of `doc`.
    #[track_caller]
    pub fn semantic_tokens(&mut self, doc: &Doc) -> Vec<Token> {
        let result = self.request(
            "textDocument/semanticTokens/full",
            json!({ "textDocument": { "uri": doc.uri } }),
        );

        tokens(&from::<Vec<u32>>(&result["data"]))
    }

    /// Where each workspace symbol matching `query` is, with its name.
    #[track_caller]
    pub fn workspace_symbols(&mut self, query: &str) -> Vec<(String, Location)> {
        let result = self.request("workspace/symbol", json!({ "query": query }));

        array(&result)
            .iter()
            .map(|symbol| (string(&symbol["name"]), location(&symbol["location"])))
            .collect()
    }

    /// Where each inlay hint of the whole of `doc` is, and the edit accepting it makes.
    #[track_caller]
    pub fn inlay_hint_edits(&mut self, doc: &Doc) -> Vec<(Position, Option<Edit>)> {
        let range = Range {
            start: super::position(&doc.text, 0),
            end: super::position(&doc.text, doc.text.len()),
        };
        let result = self.request(
            "textDocument/inlayHint",
            json!({ "textDocument": { "uri": doc.uri }, "range": range }),
        );

        array(&result)
            .iter()
            .map(|hint| {
                let edit = hint["textEdits"].get(0).map(text_edit);

                (from(&hint["position"]), edit)
            })
            .collect()
    }

    /// The URIs the workspace's diagnostics report on. The server takes this from a client
    /// whose [`Setup::capabilities`] name `textDocument.diagnostic`.
    #[track_caller]
    pub fn workspace_diagnostics(&mut self) -> Vec<String> {
        let result = self.request("workspace/diagnostic", json!({ "previousResultIds": [] }));

        array(&result["items"])
            .iter()
            .map(|item| string(&item["uri"]))
            .collect()
    }

    /// Asks `method` about `cursor`, for a query the server may refuse: its answer, or why it
    /// refused. An internal error (a panic) fails the test. `extra` is merged into the
    /// parameters.
    #[track_caller]
    pub fn try_query(
        &mut self,
        method: &str,
        doc: &Doc,
        cursor: impl Cursor,
        extra: Value,
    ) -> Result<Value, String> {
        let mut params = at(doc, doc.position(cursor));

        merge(&mut params, extra);
        self.next_id += 1;

        let id = self.next_id;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        // Not `send`, which takes an error answer for a failure of the test.
        let replies = self
            .session
            .handle_json(&message.to_string())
            .unwrap_or_else(|error| panic!("{error}: {message}"));
        let mut answered = None;

        for reply in replies {
            let mut answer: Value = serde_json::from_str(&reply).expect("JSON from the server");

            if answer["id"] == id && answer.get("method").is_none() {
                answered = Some(match answer.get("error") {
                    Some(error) => {
                        assert!(error["code"] != -32603, "the server failed: {answer}");
                        Err(string(&error["message"]))
                    }
                    None => Ok(answer["result"].take()),
                });
            } else {
                self.receive(vec![reply]);
            }
        }

        answered.unwrap_or_else(|| panic!("no answer to {message}"))
    }

    /// The outline of `doc`.
    #[track_caller]
    pub fn document_symbols(&mut self, doc: &Doc) -> Vec<Symbol> {
        let result = self.request(
            "textDocument/documentSymbol",
            json!({ "textDocument": { "uri": doc.uri } }),
        );

        array(&result).iter().map(symbol).collect()
    }

    /// The references to what is at `cursor`, without its declaration.
    #[track_caller]
    pub fn uses(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let mut params = at(doc, doc.position(cursor));

        params["context"] = json!({ "includeDeclaration": false });

        let result = self.request("textDocument/references", params);

        array(&result).iter().map(location).collect()
    }

    /// The ranges highlighted in `doc` for what is at `cursor`.
    #[track_caller]
    pub fn document_highlights(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Range> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/documentHighlight", at(doc, position));

        array(&result)
            .iter()
            .map(|highlight| from(&highlight["range"]))
            .collect()
    }

    /// The names of the call hierarchy items at `cursor`.
    #[track_caller]
    pub fn call_hierarchy_names(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<String> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/prepareCallHierarchy", at(doc, position));

        array(&result)
            .iter()
            .map(|item| string(&item["name"]))
            .collect()
    }

    /// The code lenses of `doc`.
    #[track_caller]
    pub fn code_lenses(&mut self, doc: &Doc) -> Vec<Lens> {
        let result = self.request(
            "textDocument/codeLens",
            json!({ "textDocument": { "uri": doc.uri } }),
        );

        array(&result)
            .iter()
            .map(|lens| Lens {
                range: from(&lens["range"]),
                title: string(&lens["command"]["title"]),
                command: string(&lens["command"]["command"]),
                arguments: lens["command"]["arguments"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect()
    }

    /// The generated text at `cursor`, if a metaprogram made any there.
    #[track_caller]
    pub fn expansion(&mut self, doc: &Doc, cursor: impl Cursor) -> Option<Expansion> {
        let position = doc.position(cursor);
        let result = self.request("jai/expansion", at(doc, position));

        (!result.is_null()).then(|| Expansion {
            kind: string(&result["kind"]),
            uri: string(&result["uri"]),
            text: string(&result["text"]),
        })
    }

    /// The references to what is at `cursor`, with its declaration.
    #[track_caller]
    pub fn references(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let mut params = at(doc, doc.position(cursor));

        params["context"] = json!({ "includeDeclaration": true });

        let result = self.request("textDocument/references", params);

        array(&result).iter().map(location).collect()
    }

    /// What renaming at `cursor` would replace, if it can be renamed.
    #[track_caller]
    pub fn prepare_rename(&mut self, doc: &Doc, cursor: impl Cursor) -> Option<Range> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/prepareRename", at(doc, position));

        (!result.is_null()).then(|| from(&result))
    }

    /// The edits of renaming what is at `cursor` to `name`, by document URI.
    #[track_caller]
    pub fn rename(
        &mut self,
        doc: &Doc,
        cursor: impl Cursor,
        name: &str,
    ) -> BTreeMap<String, Vec<Edit>> {
        let mut params = at(doc, doc.position(cursor));

        params["newName"] = json!(name);

        let result = self.request("textDocument/rename", params);

        changes(&result)
    }

    /// The code actions offered at `cursor`.
    #[track_caller]
    pub fn code_actions(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Action> {
        let position = doc.position(cursor);
        let range = Range {
            start: position,
            end: position,
        };

        self.code_actions_in(doc, range, None)
    }

    /// The code actions offered for `range`, of the kinds in `only` when given.
    #[track_caller]
    pub fn code_actions_in(
        &mut self,
        doc: &Doc,
        range: Range,
        only: Option<&[&str]>,
    ) -> Vec<Action> {
        let mut context = json!({ "diagnostics": [] });

        if let Some(only) = only {
            context["only"] = json!(only);
        }

        let result = self.request(
            "textDocument/codeAction",
            json!({
                "textDocument": { "uri": doc.uri },
                "range": range,
                "context": context,
            }),
        );

        array(&result).iter().map(action).collect()
    }

    /// The log lines (`window/logMessage` infos) sent since the last call.
    pub fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.logs)
    }

    /// The links of `doc`: each span and the URI it leads to.
    #[track_caller]
    pub fn document_links(&mut self, doc: &Doc) -> Vec<(Range, String)> {
        let result = self.request(
            "textDocument/documentLink",
            json!({ "textDocument": { "uri": doc.uri } }),
        );

        array(&result)
            .iter()
            .map(|link| (from(&link["range"]), string(&link["target"])))
            .collect()
    }

    /// The URI of `name`, relative to the workspace.
    #[must_use]
    pub fn uri(&self, name: &str) -> String {
        super::uri_of(&self.root.join(name)).as_str().to_owned()
    }

    pub fn close(&mut self, doc: Doc) {
        self.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": doc.uri } }),
        );
    }

    /// Grants or takes away the workspace's trust (`jai/setTrusted`).
    pub fn set_trusted(&mut self, trusted: bool) {
        self.notify("jai/setTrusted", json!({ "trusted": trusted }));
    }

    /// The type hierarchy items at `cursor`.
    #[track_caller]
    pub fn type_hierarchy(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<TypeItem> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/prepareTypeHierarchy", at(doc, position));

        type_items(&result)
    }

    /// The types directly above `item`.
    #[track_caller]
    pub fn supertypes(&mut self, item: &TypeItem) -> Vec<TypeItem> {
        type_items(&self.request("typeHierarchy/supertypes", json!({ "item": item.sent })))
    }

    /// The types directly below `item`.
    #[track_caller]
    pub fn subtypes(&mut self, item: &TypeItem) -> Vec<TypeItem> {
        type_items(&self.request("typeHierarchy/subtypes", json!({ "item": item.sent })))
    }

    /// Changes settings while the server runs (`workspace/didChangeConfiguration`).
    pub fn configure(&mut self, settings: Value) {
        self.notify(
            "workspace/didChangeConfiguration",
            json!({ "settings": { "jai": settings } }),
        );
    }

    /// `name` was written, created or deleted on disk (`workspace/didChangeWatchedFiles`).
    pub fn file_changed(&mut self, name: &str, change: FileChange) {
        let uri = self.uri(name);

        self.notify(
            "workspace/didChangeWatchedFiles",
            json!({ "changes": [{ "uri": uri, "type": change as u8 }] }),
        );
    }

    /// Makes `folders`, relative to the workspace, the workspace folders in place of `removed`.
    pub fn change_folders(&mut self, added: &[&str], removed: &[&str]) {
        let folders = |names: &[&str]| -> Vec<Value> {
            names
                .iter()
                .map(|name| json!({ "uri": self.uri(name), "name": name }))
                .collect()
        };
        let event = json!({ "added": folders(added), "removed": folders(removed) });

        self.notify(
            "workspace/didChangeWorkspaceFolders",
            json!({ "event": event }),
        );
    }

    /// Does what the transport does while no input arrives, until no work is left.
    #[track_caller]
    pub fn settle(&mut self) {
        settle::open_documents(self);
    }

    /// The inlay hints of the whole of `doc`: where each is and what it says.
    pub fn inlay_hints(&mut self, doc: &Doc) -> Vec<(Position, String)> {
        let range = Range {
            start: super::position(&doc.text, 0),
            end: super::position(&doc.text, doc.text.len()),
        };
        let result = self.request(
            "textDocument/inlayHint",
            json!({ "textDocument": { "uri": doc.uri }, "range": range }),
        );

        array(&result)
            .iter()
            .map(|hint| (from(&hint["position"]), string(&hint["label"])))
            .collect()
    }

    /// The answer to renaming what is at `cursor` to `name`, `null` when there is nothing to
    /// rename, or why the server refused. [`Server::rename`] is for one that succeeds.
    #[track_caller]
    pub fn try_rename(
        &mut self,
        doc: &Doc,
        cursor: impl Cursor,
        name: &str,
    ) -> Result<Value, String> {
        let mut params = at(doc, doc.position(cursor));

        params["newName"] = json!(name);
        self.next_id += 1;

        let id = self.next_id;
        let message = json!({
            "jsonrpc": "2.0", "id": id, "method": "textDocument/rename", "params": params,
        });
        // Not `send`, which takes an error answer for a failure of the test.
        let replies = self
            .session
            .handle_json(&message.to_string())
            .unwrap_or_else(|error| panic!("{error}: {message}"));

        for reply in replies {
            let mut answer: Value = serde_json::from_str(&reply).expect("JSON from the server");

            if answer["id"] == id && answer.get("method").is_none() {
                return match answer.get("error") {
                    Some(error) => Err(string(&error["message"])),
                    None => Ok(answer["result"].take()),
                };
            }

            self.receive(vec![reply]);
        }

        panic!("no answer to {message}")
    }

    /// Makes `edits` to `doc`, as a client applies an edit the server gave it: one change each,
    /// from the last to the first.
    #[track_caller]
    pub fn apply(&mut self, doc: &mut Doc, edits: &[Edit]) {
        let sent: Vec<Value> = from_the_end(edits)
            .into_iter()
            .map(|edit| json!({ "range": edit.range, "text": edit.text }))
            .collect();

        doc.text = applied(&doc.text, edits);
        doc.version += 1;
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": doc.uri, "version": doc.version },
                "contentChanges": sent,
            }),
        );
    }

    /// The diagnostics of `doc`, once what is waiting to be published has been.
    #[track_caller]
    pub fn diagnostics(&mut self, doc: &Doc) -> Vec<Diagnostic> {
        let messages = self.session.flush_publications().expect("publications");

        self.receive(messages);

        let published = self
            .published
            .get(&doc.uri)
            .unwrap_or_else(|| panic!("nothing was published for {}", doc.uri));

        array(published).iter().map(diagnostic).collect()
    }

    /// The call hierarchy items at `cursor`: where each one is.
    #[track_caller]
    pub fn call_hierarchy(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Location> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/prepareCallHierarchy", at(doc, position));

        array(&result).iter().map(location).collect()
    }

    /// The diagnostics of `doc`, asked for (`textDocument/diagnostic`). The server takes this from
    /// a client whose [`Setup::capabilities`] name `textDocument.diagnostic`.
    #[track_caller]
    pub fn pull_diagnostics(&mut self, doc: &Doc) -> Vec<Diagnostic> {
        let result = self.request(
            "textDocument/diagnostic",
            json!({ "textDocument": { "uri": doc.uri } }),
        );

        array(&result["items"]).iter().map(diagnostic).collect()
    }

    pub(super) fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    #[track_caller]
    pub(super) fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;

        let id = self.next_id;
        let replies = self.send(json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params,
        }));

        replies
            .into_iter()
            .find(|reply| reply["id"] == id && reply.get("method").is_none())
            .unwrap_or_else(|| panic!("no answer to {method}"))["result"]
            .take()
    }

    fn send(&mut self, message: Value) -> Vec<Value> {
        let replies = self
            .session
            .handle_json(&message.to_string())
            .unwrap_or_else(|error| panic!("{error}: {message}"));

        self.receive(replies)
    }

    /// Reads what the server sent, keeping the publications.
    fn receive(&mut self, messages: Vec<String>) -> Vec<Value> {
        messages
            .into_iter()
            .map(|text| {
                let message: Value = serde_json::from_str(&text).expect("JSON from the server");
                let logged_error =
                    message["method"] == "window/logMessage" && message["params"]["type"] == 1;

                assert!(
                    message.get("error").is_none() && !logged_error,
                    "the server failed: {message}"
                );

                if message.get("method").is_some() {
                    self.messages.push(message.clone());
                }

                if message["method"] == "window/logMessage" {
                    self.logs.push(string(&message["params"]["message"]));
                }

                if message["method"] == "textDocument/publishDiagnostics" {
                    self.published.insert(
                        string(&message["params"]["uri"]),
                        message["params"]["diagnostics"].clone(),
                    );
                }

                message
            })
            .collect()
    }
}

impl settle::Client for Server {
    fn json(&mut self) -> &mut JsonSession {
        &mut self.session
    }

    fn receive(&mut self, messages: Vec<String>) {
        Server::receive(self, messages);
    }
}

/// What happened to a file, as `FileChangeType` numbers it.
#[derive(Clone, Copy, Debug)]
pub enum FileChange {
    Created = 1,
    Changed = 2,
    Deleted = 3,
}

fn at(doc: &Doc, position: Position) -> Value {
    json!({ "textDocument": { "uri": doc.uri }, "position": position })
}

#[track_caller]
pub(super) fn string(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not a string: {value}"))
        .to_owned()
}

#[track_caller]
pub(super) fn array(value: &Value) -> &[Value] {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {value}"))
}

#[track_caller]
pub(super) fn from<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap_or_else(|error| panic!("{error}: {value}"))
}
