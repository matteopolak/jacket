//! A `jacket.toml` the client sends after the server started indexing the workspace (an editor
//! opens the folder first, then the settings and the files) still decides the program's module
//! folders: what was checked before it arrived is checked again, never kept.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};
use test_support::tmp::TempDir;

const MAIN: &str =
    "#import \"Basic\";\n#import \"Shapes\";\nmain :: () { print(\"%\\n\", shape_sides()); }\n";

const MODULE: &str = "shape_sides :: () -> int { return 4; }\n";

fn parse(out: Vec<String>) -> Vec<Value> {
    out.iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

struct Client {
    json: JsonSession,
    dir: TempDir,
    notes: Vec<String>,
}

impl Client {
    fn send(&mut self, message: &Value) -> Vec<Value> {
        let out = parse(self.json.handle_json(&message.to_string()).unwrap());

        self.answer(&out);
        out
    }

    /// Answers the server's own requests (refreshes) as an editor does.
    fn answer(&mut self, out: &[Value]) {
        for message in out {
            // What the server tells the user, and its warnings and errors: not the info lines it
            // logs (how the unit cache did).
            let info = message["params"]["type"] == 3;

            if message["method"] == "window/showMessage"
                || (message["method"] == "window/logMessage" && !info)
            {
                self.notes.push(message["params"]["message"].to_string());
            }

            if message["method"].is_string() && !message["id"].is_null() {
                let reply = json!({"jsonrpc": "2.0", "id": message["id"], "result": null});
                let more = parse(self.json.handle_json(&reply.to_string()).unwrap());

                self.answer(&more);
            }
        }
    }

    /// The transport's idle loop to its end.
    fn settle(&mut self) {
        for _ in 0..200 {
            let working = self.json.indexing_pending();
            let (_, out) = self.json.indexing_progress(working).unwrap();
            let mut out = parse(out);

            out.extend(parse(
                self.json.flush_publications_unless_interrupted().unwrap(),
            ));
            out.extend(parse(self.json.flush_lints_unless_interrupted().unwrap()));
            self.answer(&out);

            if self.json.has_background_work() {
                let out = parse(self.json.background_work().unwrap());

                self.answer(&out);
            } else if !working && !self.json.publications_pending() && !self.json.lints_pending() {
                return;
            }
        }

        panic!("the idle loop never ended");
    }

    fn open(&mut self, uri: &str, language: &str, text: &str) {
        self.send(
            &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}}),
        );
    }
}

/// The errors of the program's entry once everything settled, pulled as an editor does.
fn errors_with(settle_before_manifest: bool, inside: bool) -> Vec<String> {
    // The folder is `app`; the settings file sits above it and is never on disk, as an editor
    // that has it only as an open buffer.
    let dir = project(
        "late-manifest",
        &[("app/main.jai", MAIN), ("libs/Shapes/module.jai", MODULE)],
    );
    let mut client = Client {
        json: JsonSession::with_environment(Limits::default(), environment()),
        dir,
        notes: Vec::new(),
    };
    let root = uri_of(&client.dir.path().join("app"));
    let main = uri_of(&client.dir.path().join("app/main.jai"));
    let (toml_path, entry) = if inside {
        ("app/jacket.toml", "main.jai")
    } else {
        ("jacket.toml", "app/main.jai")
    };
    let toml = uri_of(&client.dir.path().join(toml_path));
    let text = format!(
        "[project]\nentry = [{entry:?}]\nimport-path = [{:?}]\n",
        client.dir.path().join("libs").display().to_string()
    );

    client.send(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "capabilities": {"textDocument": {"diagnostic": {}},
                         "workspace": {"diagnostics": {"refreshSupport": true}}},
        "workspaceFolders": [{"uri": root.as_str(), "name": "app"}]}}),
    );
    client.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));

    if settle_before_manifest {
        client.settle();
    }

    client.open(toml.as_str(), "toml", &text);
    client.send(
        &json!({"jsonrpc": "2.0", "method": "textDocument/didSave", "params": {
        "textDocument": {"uri": toml.as_str()}, "text": text}}),
    );
    client.open(main.as_str(), "jai", MAIN);
    client.settle();
    let mut messages = Vec::new();

    for round in 0..5 {
        let out = client.send(&json!({"jsonrpc": "2.0", "id": 10 + round, "method":
            "textDocument/diagnostic", "params": {"textDocument": {"uri": main.as_str()}}}));
        let report = out
            .iter()
            .find(|m| m["id"] == 10 + round && m.get("method").is_none());

        messages = report.map_or_else(Vec::new, |r| {
            r["result"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|d| d["severity"] == 1)
                .map(|d| d["message"].as_str().unwrap_or_default().to_string())
                .collect()
        });
        client.settle();
    }

    messages.extend(client.notes.clone());
    messages
}

#[test]
fn a_manifest_in_the_folder_sets_the_module_folders() {
    assert_eq!(errors_with(false, true), Vec::<String>::new());
}

#[test]
fn a_manifest_above_the_folder_sets_the_module_folders() {
    assert_eq!(errors_with(false, false), Vec::<String>::new());
}

#[test]
fn a_manifest_in_the_folder_sent_after_indexing_sets_the_module_folders() {
    assert_eq!(errors_with(true, true), Vec::<String>::new());
}

#[test]
fn a_manifest_above_the_folder_sent_after_indexing_sets_the_module_folders() {
    assert_eq!(errors_with(true, false), Vec::<String>::new());
}
