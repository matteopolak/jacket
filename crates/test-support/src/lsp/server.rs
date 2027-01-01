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
use std::path::{Path, PathBuf};

use jai_language_server::{Environment, JsonSession, Limits, Position, Range};
use jaic::target::TargetOs;
use serde_json::{Value, json};

use crate::tmp::TempDir;

/// Where documents that are only in the editor live.
const EDITOR_ROOT: &str = "/lsp-test";

/// How a [`Server`] is started.
pub struct Setup {
    environment: Environment,
    project: Option<TempDir>,
    folder: Option<PathBuf>,
    options: Value,
    capabilities: Value,
    defer_compiles: bool,
    check_library_bodies: bool,
}

impl Setup {
    fn new(environment: Environment) -> Self {
        Self {
            environment,
            project: None,
            folder: None,
            options: json!({}),
            capabilities: json!({}),
            defer_compiles: false,
            check_library_bodies: false,
        }
    }

    /// Without the runtime support or stack traces: for programs that import nothing.
    #[must_use]
    pub fn lean() -> Self {
        Self::new(super::lean_environment())
    }

    /// Against the repository's stdlib.
    #[must_use]
    pub fn stdlib() -> Self {
        Self::new(super::environment())
    }

    /// [`Setup::stdlib`] plus a `modules` directory beside the main file, for `os`.
    #[must_use]
    pub fn modules(os: TargetOs) -> Self {
        Self::new(super::modules_environment(Some(os)))
    }

    /// A compiler environment the other constructors don't build.
    #[must_use]
    pub fn environment(environment: Environment) -> Self {
        Self::new(environment)
    }

    /// [`Setup::lean`] over an in-memory file system holding `files` (named relative to
    /// `/lsp-test`), with its `modules` directory as the module search path.
    #[must_use]
    pub fn virtual_modules(files: &[(&str, &str)]) -> Self {
        let mut fs = jaic::sema::VirtualFs::default();

        for (name, text) in files {
            fs.insert(format!("{EDITOR_ROOT}/{name}"), text.as_bytes());
        }

        Self::new(Environment {
            services: None,
            fs: std::sync::Arc::new(fs),
            options: std::sync::Arc::new(|_| {
                let mut options = jaic::sema::Options::host();

                options.runtime_support = false;
                options.stack_trace = false;
                options.import_paths = vec![PathBuf::from(EDITOR_ROOT).join("modules")];
                options.preload = None;
                options
            }),
        })
    }

    /// The client's capabilities, merged over what is already set.
    #[must_use]
    pub fn capabilities(mut self, capabilities: Value) -> Self {
        merge(&mut self.capabilities, capabilities);
        self
    }

    /// Writes `files` to a temporary folder and opens it as the workspace. The folder lives as
    /// long as the server.
    #[must_use]
    pub fn project(mut self, files: &[(&str, &str)]) -> Self {
        self.project = Some(super::project("project", files));
        self
    }

    /// Opens a folder the test made itself as the workspace, by the path given (which may be a
    /// symbolic link to it). The caller keeps it alive. Not with [`Setup::project`].
    #[must_use]
    pub fn workspace_at(mut self, folder: &Path) -> Self {
        self.folder = Some(folder.to_path_buf());
        self
    }

    /// Requests answer without compiling, as while the user is typing.
    #[must_use]
    pub fn defer_compiles(mut self) -> Self {
        self.defer_compiles = true;
        self
    }

    /// Compiles check every library body, not only the ones something observes.
    #[must_use]
    pub fn check_library_bodies(mut self) -> Self {
        self.check_library_bodies = true;
        self
    }

    /// `initializationOptions.completion.autoImport: false`.
    #[must_use]
    pub fn without_auto_import(mut self) -> Self {
        self.options["completion"]["autoImport"] = json!(false);
        self
    }

    /// A client that takes snippets in completion items.
    #[must_use]
    pub fn snippets(mut self) -> Self {
        self.capabilities["textDocument"]["completion"]["completionItem"]["snippetSupport"] =
            json!(true);
        self
    }

    /// `initializationOptions`, merged over what is already set.
    #[must_use]
    pub fn settings(mut self, settings: Value) -> Self {
        merge(&mut self.options, settings);
        self
    }

    /// Starts the server and does the `initialize` handshake.
    #[must_use]
    pub fn start(self) -> Server {
        let folder = self
            .folder
            .or_else(|| self.project.as_ref().map(|dir| dir.path().to_path_buf()));
        let root = folder.clone().unwrap_or_else(|| PathBuf::from(EDITOR_ROOT));
        let mut session = JsonSession::new(Limits::default(), self.environment);

        // Publications wait for `Server::diagnostics`, so a request compiles what it needs.
        session.defer_publications(true);
        session.defer_compiles(self.defer_compiles);

        if self.check_library_bodies {
            session.session().defer_library_bodies(false);
        }

        let mut server = Server {
            session,
            root,
            next_id: 0,
            published: BTreeMap::new(),
            _project: self.project,
        };
        let folders =
            folder.map(|path| json!([{ "uri": super::uri_of(&path).as_str(), "name": "project" }]));

        server.request(
            "initialize",
            json!({
                "workspaceFolders": folders,
                "capabilities": self.capabilities,
                "initializationOptions": self.options,
            }),
        );
        server.notify("initialized", json!({}));
        server
    }

    /// Starts the server with `text` open as `main.jai`.
    #[must_use]
    pub fn open(self, text: &str) -> (Server, Doc) {
        let mut server = self.start();
        let doc = server.open("main.jai", text);

        (server, doc)
    }
}

/// An open document.
pub struct Doc {
    uri: String,
    text: String,
    version: i32,
}

impl Doc {
    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The text the server has.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The position `cursor` names.
    #[must_use]
    #[track_caller]
    pub fn position(&self, cursor: impl Cursor) -> Position {
        cursor.position(&self.text)
    }

    /// `position`'s line with a `^` under it.
    fn show(&self, position: Position) -> String {
        let line = self
            .text
            .split('\n')
            .nth(position.line as usize)
            .unwrap_or_default();
        let number = position.line + 1;
        let margin = " ".repeat(number.to_string().len());

        format!(
            "{}:{number}:{}\n {number} | {line}\n {margin} | {}^",
            self.uri,
            position.character + 1,
            " ".repeat(position.character as usize)
        )
    }
}

/// A place in a document: marker text (`"copy(|b)"`), or a [`Position`].
pub trait Cursor {
    fn position(&self, text: &str) -> Position;
}

impl Cursor for &str {
    #[track_caller]
    fn position(&self, text: &str) -> Position {
        let (before, after) = self.split_once('|').unwrap_or(("", self));

        assert!(!after.contains('|'), "two `|` in the cursor {self:?}");

        let start = find_once(text, &format!("{before}{after}"), self);

        super::position(text, start + before.len())
    }
}

impl Cursor for Position {
    fn position(&self, _: &str) -> Position {
        *self
    }
}

/// One change of a range, as an editor sends while someone types. `marked` is text that occurs
/// exactly once, with `|` around the part `new` takes the place of: `"f(|a, b|)"` replaces the
/// arguments, `"f(a|)"` inserts after `a`, and without a `|` the whole of it is replaced.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    pub marked: &'a str,
    pub new: &'a str,
}

impl Change<'_> {
    /// The bytes of `text` that are replaced.
    #[track_caller]
    fn span(self, text: &str) -> std::ops::Range<usize> {
        let parts: Vec<&str> = self.marked.split('|').collect();
        let (before, replaced, after) = match parts[..] {
            [all] => ("", all, ""),
            [before, after] => (before, "", after),
            [before, replaced, after] => (before, replaced, after),
            _ => panic!("more than two `|` in the change {:?}", self.marked),
        };
        let start = find_once(text, &format!("{before}{replaced}{after}"), self.marked);

        start + before.len()..start + before.len() + replaced.len()
    }
}

/// Where `marker` is in `text`, which must be in one place only.
#[track_caller]
fn find_once(text: &str, marker: &str, written: &str) -> usize {
    let mut found = text.match_indices(marker);
    let (start, _) = found
        .next()
        .unwrap_or_else(|| panic!("the marker {written:?} is not in:\n{text}"));

    assert!(
        found.next().is_none(),
        "the marker {written:?} is in more than one place in:\n{text}"
    );
    start
}

/// What an answer's text must be.
#[derive(Clone, Copy, Debug)]
pub enum Expect<'a> {
    Is(&'a str),
    StartsWith(&'a str),
    Has(&'a str),
    Lacks(&'a str),
}

impl Expect<'_> {
    fn holds(self, text: &str) -> bool {
        match self {
            Self::Is(expected) => text == expected,
            Self::StartsWith(expected) => text.starts_with(expected),
            Self::Has(expected) => text.contains(expected),
            Self::Lacks(unwanted) => !text.contains(unwanted),
        }
    }
}

/// A hover the server answered.
#[derive(Debug)]
pub struct Hover {
    pub text: String,
    pub range: Range,
    place: String,
}

impl Hover {
    /// Panics unless the text is all of `expected`.
    #[track_caller]
    pub fn check(&self, expected: &[Expect]) {
        let failed: Vec<&Expect> = expected.iter().filter(|e| !e.holds(&self.text)).collect();

        assert!(
            failed.is_empty(),
            "hover at {}\nexpected: {failed:#?}\nactual:\n{}",
            self.place,
            self.text
        );
    }
}

/// A diagnostic as published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The `code` on the wire: `check`, `parser`, a lint rule's name.
    pub code: String,
    pub message: String,
    pub range: Range,
    /// 1 error, 2 warning, 3 information, 4 hint.
    pub severity: u8,
    /// `relatedInformation`: the places the message refers to, and what is said of each.
    pub related: Vec<(Location, String)>,
}

/// A range of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub uri: String,
    pub range: Range,
}

/// A replacement of `range` with `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range,
    pub text: String,
}

/// One item of a completion list.
#[derive(Clone, Debug)]
pub struct Item {
    pub label: String,
    /// `CompletionItemKind` on the wire.
    pub kind: u8,
    pub detail: String,
    /// The documentation, when the item carries it.
    pub documentation: Option<String>,
    /// What accepting writes, when that isn't the label.
    pub insert: Option<String>,
    /// What accepting replaces.
    pub replace: Option<Range>,
    /// The module an auto-import comes from.
    pub label_description: Option<String>,
    pub sort_text: Option<String>,
    pub filter_text: Option<String>,
    /// `insert` is a snippet.
    pub snippet: bool,
    /// Accepting asks the client for signature help.
    pub asks_signature_help: bool,
    pub preselect: bool,
    pub deprecated: bool,
    /// Edits elsewhere, made when the item is accepted.
    pub additional_edits: Vec<Edit>,
    /// The item as sent, for `completionItem/resolve`.
    sent: Value,
}

impl Item {
    /// The item as the server sent it, for what no field here holds.
    #[must_use]
    pub fn sent(&self) -> &Value {
        &self.sent
    }
}

/// A completion list.
#[derive(Debug)]
pub struct Completion {
    pub items: Vec<Item>,
    pub is_incomplete: bool,
    place: String,
}

impl Completion {
    #[must_use]
    pub fn labels(&self) -> Vec<&str> {
        self.items.iter().map(|item| item.label.as_str()).collect()
    }

    /// The first item labelled `label`.
    #[must_use]
    pub fn find(&self, label: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.label == label)
    }

    /// The first item labelled `label`, which must be offered.
    #[must_use]
    #[track_caller]
    pub fn item(&self, label: &str) -> &Item {
        self.find(label).unwrap_or_else(|| {
            panic!(
                "completion at {}\n`{label}` is not offered: {:?}",
                self.place,
                self.labels()
            )
        })
    }

    /// Panics unless every one of `offered` is a label and none of `absent` is.
    #[track_caller]
    pub fn check(&self, offered: &[&str], absent: &[&str]) {
        let labels = self.labels();
        let missing: Vec<&&str> = offered.iter().filter(|l| !labels.contains(l)).collect();
        let unwanted: Vec<&&str> = absent.iter().filter(|l| labels.contains(l)).collect();

        assert!(
            missing.is_empty() && unwanted.is_empty(),
            "completion at {}\nnot offered: {missing:?}\noffered but shouldn't be: {unwanted:?}\n\
             actual: {labels:?}",
            self.place
        );
    }
}

/// A running language server.
pub struct Server {
    session: JsonSession,
    root: PathBuf,
    next_id: i64,
    published: BTreeMap<String, Value>,
    /// Removed with the server.
    _project: Option<TempDir>,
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
        loop {
            let messages = if self.session.publications_pending() {
                self.session.flush_publications()
            } else if self.session.has_background_work() {
                self.session.background_work()
            } else if self.session.compile_pending() {
                self.session.warm_pending()
            } else {
                break;
            };

            self.receive(messages.unwrap_or_else(|error| panic!("{error}")));
        }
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

    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    #[track_caller]
    fn request(&mut self, method: &str, params: Value) -> Value {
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

/// What happened to a file, as `FileChangeType` numbers it.
#[derive(Clone, Copy, Debug)]
pub enum FileChange {
    Created = 1,
    Changed = 2,
    Deleted = 3,
}

fn merge(into: &mut Value, from: Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                merge(into.entry(key).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from,
    }
}

#[track_caller]
fn location(value: &Value) -> Location {
    Location {
        uri: string(&value["uri"]),
        range: from(&value["range"]),
    }
}

#[track_caller]
fn diagnostic(value: &Value) -> Diagnostic {
    Diagnostic {
        code: value["code"].as_str().unwrap_or_default().to_owned(),
        message: string(&value["message"]),
        range: from(&value["range"]),
        severity: from(&value["severity"]),
        related: value["relatedInformation"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|related| (location(&related["location"]), string(&related["message"])))
            .collect(),
    }
}

#[track_caller]
fn item(value: &Value) -> Item {
    let optional = |value: &Value| value.as_str().map(str::to_owned);
    let edit = |value: &Value| Edit {
        range: from(&value["range"]),
        text: string(&value["newText"]),
    };
    let replacing = value.get("textEdit").map(edit);

    Item {
        label: string(&value["label"]),
        kind: from(&value["kind"]),
        detail: optional(&value["detail"]).unwrap_or_default(),
        documentation: optional(&value["documentation"]["value"]),
        insert: match &replacing {
            Some(edit) => Some(edit.text.clone()),
            None => optional(&value["insertText"]),
        }
        .filter(|text| *text != string(&value["label"])),
        replace: replacing.map(|edit| edit.range),
        label_description: optional(&value["labelDetails"]["description"]),
        sort_text: optional(&value["sortText"]),
        filter_text: optional(&value["filterText"]),
        snippet: value["insertTextFormat"] == 2,
        asks_signature_help: !value["command"].is_null(),
        preselect: value["preselect"] == true,
        deprecated: value["tags"]
            .as_array()
            .is_some_and(|t| t.contains(&json!(1))),
        additional_edits: value["additionalTextEdits"]
            .as_array()
            .into_iter()
            .flatten()
            .map(edit)
            .collect(),
        sent: value.clone(),
    }
}

fn at(doc: &Doc, position: Position) -> Value {
    json!({ "textDocument": { "uri": doc.uri }, "position": position })
}

#[track_caller]
fn string(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not a string: {value}"))
        .to_owned()
}

#[track_caller]
fn array(value: &Value) -> &[Value] {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {value}"))
}

#[track_caller]
fn from<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap_or_else(|error| panic!("{error}: {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "a := 1;\nb := a + a;\n";

    fn column(cursor: &str) -> (u32, u32) {
        let at = cursor.position(TEXT);

        (at.line, at.character)
    }

    #[test]
    fn a_cursor_is_at_the_start_of_its_marker_or_at_the_bar() {
        assert_eq!(column("b := a"), (1, 0));
        assert_eq!(column("a |+ a"), (1, 7));
    }

    #[test]
    #[should_panic(expected = "more than one place")]
    fn a_marker_that_occurs_twice_is_refused() {
        column(":=");
    }

    #[test]
    #[should_panic(expected = "is not in")]
    fn a_marker_that_does_not_occur_is_refused() {
        column("c :=");
    }

    #[test]
    fn a_change_replaces_what_is_between_the_bars() {
        let replaced = |marked| {
            let change = Change {
                marked,
                new: "",
            };

            &TEXT[change.span(TEXT)]
        };

        assert_eq!(replaced("b := a"), "b := a");
        assert_eq!(replaced("b := |a| + a"), "a");
        assert_eq!(replaced("b |:= a"), "");
    }

    /// The server holds the text the `Doc` says it does: after characters of two, three and
    /// four bytes on the changed line, and with several changes in one notification, each
    /// placed in the text the one before left.
    #[test]
    fn range_changes_leave_the_server_with_the_documents_text() {
        const BEFORE: &str = "main :: () {\n    s := \"é€𝄞\"; first := 1; second := first;\n}\n";
        const AFTER: &str = "main :: () {\n    s := \"é€𝄞𝄞\"; count := true; second := count;\n}\n";
        let (mut server, mut typed) = Setup::lean().open(BEFORE);
        let changes = [
            ("é€𝄞|", "𝄞"),
            ("|first| := 1", "count"),
            (":= |1|;", "true"),
            ("second := |first|", "count"),
        ];

        server.change(
            &mut typed,
            &changes.map(|(marked, new)| Change {
                marked,
                new,
            }),
        );

        assert_eq!(typed.text(), AFTER);

        let (mut fresh_server, fresh) = Setup::lean().open(AFTER);

        for cursor in ["count :=", "second :=", "= |count;"] {
            let got = server.hover(&typed, cursor);
            let want = fresh_server.hover(&fresh, cursor);

            assert_eq!((got.text, got.range), (want.text, want.range), "{cursor}");
        }

        assert_eq!(
            server.definition(&typed, "= |count;")[0].range,
            fresh_server.definition(&fresh, "= |count;")[0].range
        );
        assert_eq!(server.diagnostics(&typed), fresh_server.diagnostics(&fresh));
    }

    #[test]
    fn a_completion_item_carries_what_accepting_it_does() {
        let (mut server, main) = Setup::lean()
            .snippets()
            .open("sum :: (a: int) {}\nmain :: () { su }\n");
        let list = server.completion(&main, "su| }");

        list.check(&["sum"], &["a"]);

        let sum = list.item("sum");

        assert!(sum.snippet, "{sum:?}");
        assert_eq!(
            sum.replace.map(|range| range.start),
            Some(main.position("su }"))
        );
    }

    #[test]
    #[should_panic(expected = "expected: [\n    Has(\n        \"u8\",")]
    fn a_failed_check_shows_what_was_expected_and_where() {
        let (mut server, main) = Setup::lean().open(TEXT);

        server.hover(&main, "b :=").check(&[Expect::Has("u8")]);
    }
}
