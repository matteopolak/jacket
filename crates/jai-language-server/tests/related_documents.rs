//! A pull of one open file carries the reports of the other open files for a client that takes
//! them (`relatedDocumentSupport`), so an edit in a file shows in the files that load it for a
//! client that pulls only the file it edited.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};

fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
const CHANGED: &str = "value :: () -> string {\n    return \"a\";\n}\n";
const MAIN: &str = "#load \"lib.jai\";\n\nmain :: () {\n    n: int = value();\n}\n";

/// A server with `lib.jai` and `main.jai` open, for a client whose diagnostic capability is
/// `capability`.
struct Client {
    json: JsonSession,
    lib: String,
    main: String,
    requests: u64,
    _dir: test_support::TempDir,
}

impl Client {
    fn new(capability: Value) -> Self {
        let dir = project("related-documents", &[("lib.jai", LIB), ("main.jai", MAIN)]);
        let lib = uri_of(&dir.path().join("lib.jai")).as_str().to_string();
        let main = uri_of(&dir.path().join("main.jai")).as_str().to_string();
        let mut json = JsonSession::new(Limits::default(), environment());

        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "capabilities": {"textDocument": {"diagnostic": capability}},
                "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
        );
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        );

        for (uri, text) in [(&lib, LIB), (&main, MAIN)] {
            send(
                &mut json,
                &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                    "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
            );
        }

        Self {
            json,
            lib,
            main,
            requests: 1,
            _dir: dir,
        }
    }

    fn edit_lib(&mut self, version: i64, text: &str) {
        send(
            &mut self.json,
            &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": self.lib, "version": version},
                "contentChanges": [{"text": text}]}}),
        );
    }

    /// The report of a pull of `lib.jai`.
    fn pull_lib(&mut self) -> Value {
        self.requests += 1;
        let id = self.requests;
        let answers = send(
            &mut self.json,
            &json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/diagnostic", "params": {
                "textDocument": {"uri": self.lib}}}),
        );

        answers
            .iter()
            .find(|m| m["id"] == id)
            .unwrap_or_else(|| panic!("the pull was not answered: {answers:?}"))["result"]
            .clone()
    }
}

/// The report of a pull of `lib.jai` after an unsaved edit to it, and the uri of `main.jai`.
fn pull_after_edit(capability: Value) -> (Value, String) {
    let mut client = Client::new(capability);

    client.edit_lib(2, CHANGED);

    (client.pull_lib(), client.main.clone())
}

#[test]
fn a_pull_carries_the_files_that_load_the_edited_one_for_a_client_that_takes_them() {
    let (report, main) = pull_after_edit(json!({"relatedDocumentSupport": true}));
    let related = &report["relatedDocuments"][&main];

    assert_eq!(report["kind"], "full", "{report}");
    assert_eq!(related["kind"], "full", "{report}");
    assert!(
        related["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|d| d["severity"] == 1)),
        "main.jai shows the type error the edit caused: {report}"
    );
}

#[test]
fn a_pull_from_a_client_that_does_not_take_them_carries_none() {
    let (report, _) = pull_after_edit(json!({}));

    assert!(report.get("relatedDocuments").is_none(), "{report}");
}

/// An editor that opens a program's files pulls each of them: the reports of all the others are
/// made again only when something may have changed them, not once for every pull.
#[test]
fn the_related_files_are_reported_again_only_after_a_change() {
    let mut client = Client::new(json!({"relatedDocumentSupport": true}));
    let main = client.main.clone();

    let first = client.pull_lib();

    // A pull that had to compile is not taken for the last word on the others, so the reports
    // may ride along once more.
    client.pull_lib();
    let unchanged = client.pull_lib();

    assert!(first["relatedDocuments"][&main].is_object(), "{first}");
    assert!(unchanged.get("relatedDocuments").is_none(), "{unchanged}");

    client.edit_lib(2, CHANGED);
    let edited = client.pull_lib();

    assert!(edited["relatedDocuments"][&main].is_object(), "{edited}");
}

const ONE: &str = "#load \"shared.jai\";\nflag :: () {}\nmain :: () { use(); }\n";
const TWO: &str = "#load \"shared.jai\";\nmain :: () { use(); }\n";
const SHARED: &str = "use :: () {\n    flag();\n}\n";

/// A file of two programs has the errors of both, which a pull of it says. The report that
/// rides along with a pull of another file must say the same.
#[test]
fn a_related_report_says_what_a_pull_of_that_file_says() {
    let manifest = "[project]\nentry = [\"one.jai\", \"two.jai\"]\n";
    let files = [("one.jai", ONE), ("two.jai", TWO), ("shared.jai", SHARED)];
    let mut all = vec![("jacket.toml", manifest)];

    all.extend(files);
    let dir = project("related-shared", &all);
    let uri = |name: &str| uri_of(&dir.path().join(name)).as_str().to_string();
    let mut json = JsonSession::new(Limits::default(), environment());

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": {"relatedDocumentSupport": true}}},
            "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    for (name, text) in files {
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {"uri": uri(name), "languageId": "jai", "version": 1, "text": text}}}),
        );
    }

    send(
        &mut json,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "workspace/diagnostic",
            "params": {"previousResultIds": []}}),
    );

    while json.has_background_work() {
        json.background_work().unwrap();
    }

    let pull = |json: &mut JsonSession, id: u64, name: &str| {
        let answers = send(
            json,
            &json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/diagnostic", "params": {
                "textDocument": {"uri": uri(name)}}}),
        );

        answers
            .iter()
            .find(|m| m["id"] == id)
            .unwrap_or_else(|| panic!("the pull was not answered: {answers:?}"))["result"]
            .clone()
    };
    let related =
        pull(&mut json, 3, "one.jai")["relatedDocuments"][uri("shared.jai")]["items"].clone();
    let direct = pull(&mut json, 4, "shared.jai")["items"].clone();

    assert_eq!(related, direct);
}
