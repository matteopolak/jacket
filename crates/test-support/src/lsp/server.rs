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
use std::path::PathBuf;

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
    options: Value,
    defer_compiles: bool,
    check_library_bodies: bool,
}

impl Setup {
    fn new(environment: Environment) -> Self {
        Self {
            environment,
            project: None,
            options: json!({}),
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

    /// Writes `files` to a temporary folder and opens it as the workspace. The folder lives as
    /// long as the server.
    #[must_use]
    pub fn project(mut self, files: &[(&str, &str)]) -> Self {
        self.project = Some(super::project("project", files));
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

    /// Starts the server and does the `initialize` handshake.
    #[must_use]
    pub fn start(self) -> Server {
        let root = self.project.as_ref().map_or_else(
            || PathBuf::from(EDITOR_ROOT),
            |dir| dir.path().to_path_buf(),
        );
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
            project: self.project,
        };
        let folders = server
            .project
            .as_ref()
            .map(|dir| json!([{ "uri": super::uri_of(dir.path()).as_str(), "name": "project" }]));

        server.request(
            "initialize",
            json!({
                "workspaceFolders": folders,
                "capabilities": {},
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
#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The `code` on the wire: `check`, `parser`, a lint rule's name.
    pub code: String,
    pub message: String,
}

/// A running language server.
pub struct Server {
    session: JsonSession,
    root: PathBuf,
    next_id: i64,
    published: BTreeMap<String, Value>,
    project: Option<TempDir>,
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

    /// Opens `name` of the project folder as it is on disk.
    #[track_caller]
    pub fn open_disk(&mut self, name: &str) -> Doc {
        let dir = self
            .project
            .as_ref()
            .expect("the server has no project folder");
        let text = std::fs::read_to_string(dir.path().join(name))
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

    /// The ranges go to definition names.
    #[track_caller]
    pub fn definition(&mut self, doc: &Doc, cursor: impl Cursor) -> Vec<Range> {
        let position = doc.position(cursor);
        let result = self.request("textDocument/definition", at(doc, position));

        array(&result)
            .iter()
            .map(|location| from(&location["range"]))
            .collect()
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

        array(published)
            .iter()
            .map(|diagnostic| Diagnostic {
                code: diagnostic["code"].as_str().unwrap_or_default().to_owned(),
                message: string(&diagnostic["message"]),
            })
            .collect()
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
            server.definition(&typed, "= |count;"),
            fresh_server.definition(&fresh, "= |count;")
        );
        assert_eq!(server.diagnostics(&typed), fresh_server.diagnostics(&fresh));
    }

    #[test]
    #[should_panic(expected = "expected: [\n    Has(\n        \"u8\",")]
    fn a_failed_check_shows_what_was_expected_and_where() {
        let (mut server, main) = Setup::lean().open(TEXT);

        server.hover(&main, "b :=").check(&[Expect::Has("u8")]);
    }
}
