//! A session started with the capabilities Helix and Zed send: the server asks each of them only
//! what it said it handles, sends `jai/*` notifications only to a client that opted in, and
//! still answers hover, completion, inlay hints and diagnostics when the client has no pull
//! diagnostics.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, project, uri_of};
use test_support::tmp::TempDir;

/// `initialize` capabilities of Helix, as its language client serializes them: the
/// `ClientCapabilities` built in `initialize` of `helix-lsp/src/client.rs` at
/// <https://github.com/helix-editor/helix/blob/ffcec2edeb996a0169ca50e5d3e707cf1a1fb4b4/helix-lsp/src/client.rs>
/// (snippets on). Helix's LSP types name the workspace pull-diagnostics capability
/// `workspace.diagnostic`, where the specification says `workspace.diagnostics`.
const HELIX: &str = include_str!("client_capabilities/helix.json");

/// `default_initialize_params` of `crates/lsp/src/lsp.rs` in Zed at
/// <https://github.com/zed-industries/zed/blob/3e2624fd97a3af7744eb4413d8ebbc8598662722/crates/lsp/src/lsp.rs>
/// with `pull_diagnostics` on; the semantic token type and modifier lists are shortened to the
/// common names. [`zed_push_only`] is the same with it off, which leaves out both pull
/// capabilities.
const ZED: &str = include_str!("client_capabilities/zed.json");

const TEXT: &str = "\
// Adds two numbers.
add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    total := add(1, 2);
    missing_name;
}
";

fn zed_push_only() -> Value {
    let mut caps: Value = serde_json::from_str(ZED).unwrap();

    caps["workspace"]
        .as_object_mut()
        .unwrap()
        .remove("diagnostics");
    caps["textDocument"]
        .as_object_mut()
        .unwrap()
        .remove("diagnostic");
    caps
}

fn parse(out: Vec<String>) -> Vec<Value> {
    out.iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

/// A client: a session, and everything the server has sent it so far.
struct Client {
    json: JsonSession,
    caps: Value,
    sent: Vec<Value>,
    next_id: i64,
    uri: String,
    dir: TempDir,
    _store: TempDir,
}

impl Client {
    fn start(caps: Value, options: Value) -> Client {
        let dir = project("replay", &[("main.jai", TEXT)]);
        let store = TempDir::new("jailsp-replay-store");
        let mut json = JsonSession::with_environment(Limits::default(), environment());

        json.set_index_store(Some(store.path().to_path_buf()));
        let mut client = Client {
            json,
            caps: caps.clone(),
            sent: Vec::new(),
            next_id: 100,
            uri: uri_of(&dir.path().join("main.jai")).as_str().to_string(),
            dir,
            _store: store,
        };
        let root = uri_of(client.dir.path());

        client.send(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": caps, "initializationOptions": options,
            "workspaceFolders": [{"uri": root.as_str(), "name": "w"}]}}),
        );
        client.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
        client.send(
            &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": client.uri, "languageId": "jai", "version": 1, "text": TEXT}}}),
        );
        client.settle();
        client
    }

    /// Sends `message`, records what comes back, and answers the server's requests with `null`.
    fn send(&mut self, message: &Value) -> Vec<Value> {
        let out = parse(self.json.handle_json(&message.to_string()).unwrap());

        self.take(out)
    }

    fn take(&mut self, out: Vec<Value>) -> Vec<Value> {
        for message in &out {
            if message["method"].is_string() && !message["id"].is_null() {
                let reply = json!({"jsonrpc": "2.0", "id": message["id"], "result": null});
                let more = parse(self.json.handle_json(&reply.to_string()).unwrap());

                self.sent.push(message.clone());
                self.take(more);
            } else {
                self.sent.push(message.clone());
            }
        }

        out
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
            out.extend(parse(self.json.program_status().unwrap()));
            self.take(out);

            if self.json.has_background_work() {
                let out = parse(self.json.background_work().unwrap());

                self.take(out);
            } else if !working && !self.json.publications_pending() && !self.json.lints_pending() {
                return;
            }
        }

        panic!("the idle loop never ended");
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let out =
            self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));

        out.into_iter()
            .find(|m| m["id"] == id && m.get("method").is_none())
            .unwrap_or_else(|| panic!("no answer to {method}"))["result"]
            .clone()
    }

    fn at(&self, line: u32, character: u32) -> Value {
        json!({"textDocument": {"uri": self.uri}, "position": {"line": line, "character": character}})
    }

    fn supported(&self, pointer: &str) -> bool {
        self.caps.pointer(pointer).and_then(Value::as_bool) == Some(true)
    }

    fn pulls(&self) -> bool {
        self.caps.pointer("/textDocument/diagnostic").is_some()
    }

    fn methods(&self, kind: &str) -> Vec<String> {
        self.sent
            .iter()
            .filter(|m| m["method"].is_string() && m["id"].is_null() == (kind == "notification"))
            .map(|m| m["method"].as_str().unwrap().to_string())
            .collect()
    }

    /// Every request the server sent was one this client advertised.
    fn assert_requests_are_supported(&self) {
        for message in self
            .sent
            .iter()
            .filter(|m| m["method"].is_string() && !m["id"].is_null())
        {
            let method = message["method"].as_str().unwrap();
            let allowed = match method {
                "window/workDoneProgress/create" => self.supported("/window/workDoneProgress"),
                // Helix writes the capability `diagnostic`, the specification `diagnostics`.
                "workspace/diagnostic/refresh" => {
                    self.pulls()
                        && (self.supported("/workspace/diagnostics/refreshSupport")
                            || self.supported("/workspace/diagnostic/refreshSupport"))
                }
                "workspace/inlayHint/refresh" => {
                    self.supported("/workspace/inlayHint/refreshSupport")
                }
                "workspace/semanticTokens/refresh" => {
                    self.supported("/workspace/semanticTokens/refreshSupport")
                }
                "workspace/codeLens/refresh" => {
                    self.supported("/workspace/codeLens/refreshSupport")
                }
                "client/registerCapability" => {
                    self.supported("/workspace/didChangeWatchedFiles/dynamicRegistration")
                }
                "window/showMessageRequest" => {
                    self.caps.pointer("/window/showMessage").is_some()
                        && message["params"]["actions"]
                            .as_array()
                            .is_some_and(|actions| !actions.is_empty())
                }
                _ => false,
            };

            assert!(
                allowed,
                "{method} was sent to a client that did not advertise it: {message}"
            );
        }
    }
}

fn edit(client: &mut Client, text: &str, version: u32) {
    client.send(
        &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
        "textDocument": {"uri": client.uri, "version": version},
        "contentChanges": [{"text": text}]}}),
    );
    client.settle();
}

/// The project's settings file changed on disk.
fn settings_changed(client: &mut Client) {
    let uri = uri_of(&client.dir.path().join("jacket.toml"));

    client.send(
        &json!({"jsonrpc": "2.0", "method": "workspace/didChangeWatchedFiles", "params": {
        "changes": [{"uri": uri.as_str(), "type": 2}]}}),
    );
    client.settle();
}

/// The diagnostics of the open file as the client gets them: pulled, or the last push.
fn diagnostics(client: &mut Client) -> Vec<Value> {
    if client.pulls() {
        let report = client.request(
            "textDocument/diagnostic",
            json!({"textDocument": {"uri": client.uri}}),
        );

        return report["items"].as_array().cloned().unwrap_or_default();
    }

    client
        .sent
        .iter()
        .rev()
        .find(|m| {
            m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == client.uri
        })
        .map(|m| m["params"]["diagnostics"].as_array().unwrap().clone())
        .unwrap_or_default()
}

/// The features a client uses all day, answered.
fn assert_features_work(client: &mut Client) {
    let found = diagnostics(client);

    assert!(
        found.iter().any(|d| d["range"]["start"]["line"] == 7),
        "no error on `missing_name`: {found:?}"
    );
    let hover = client.request("textDocument/hover", client.at(6, 15));

    assert!(hover.to_string().contains("Adds two numbers"), "{hover}");
    let items = client.request("textDocument/completion", client.at(6, 16));
    let items = items["items"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| items.as_array().cloned().unwrap());

    assert!(
        items.iter().any(|item| item["label"] == "add"),
        "no completion for `add`"
    );
    let hints = client.request(
        "textDocument/inlayHint",
        json!({"textDocument": {"uri": client.uri},
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 9, "character": 0}}}),
    );

    assert!(
        hints
            .as_array()
            .is_some_and(|hints| hints.iter().any(|h| h.to_string().contains("int"))),
        "no type hint for `total`: {hints}"
    );
}

#[test]
fn helix_is_asked_only_what_it_advertises_and_pulls_its_diagnostics() {
    let caps: Value = serde_json::from_str(HELIX).unwrap();
    let mut client = Client::start(caps, json!({}));

    assert_features_work(&mut client);
    edit(&mut client, &TEXT.replace("-> int", "-> float"), 2);
    client.assert_requests_are_supported();
    // Nothing is pushed to a client that pulls.
    assert!(
        !client
            .methods("notification")
            .contains(&"textDocument/publishDiagnostics".into())
    );
    // A changed setting asks it to pull again: its capability is written `diagnostic`.
    settings_changed(&mut client);
    assert!(
        client
            .methods("request")
            .contains(&"workspace/diagnostic/refresh".into())
    );
    assert!(
        !client
            .methods("request")
            .contains(&"workspace/inlayHint/refresh".into())
    );
}

#[test]
fn zed_is_asked_only_what_it_advertises() {
    let caps: Value = serde_json::from_str(ZED).unwrap();
    let mut client = Client::start(caps, json!({}));

    assert_features_work(&mut client);
    edit(&mut client, &TEXT.replace("-> int", "-> float"), 2);
    settings_changed(&mut client);
    client.assert_requests_are_supported();
    assert!(
        client
            .methods("request")
            .contains(&"workspace/diagnostic/refresh".into())
    );
}

#[test]
fn zed_without_pull_diagnostics_gets_them_pushed_and_no_pull_refresh() {
    let mut client = Client::start(zed_push_only(), json!({}));

    assert_features_work(&mut client);
    edit(&mut client, &TEXT.replace("missing_name;", ""), 2);
    client.assert_requests_are_supported();
    assert!(
        !client
            .methods("request")
            .contains(&"workspace/diagnostic/refresh".into())
    );
    assert!(
        diagnostics(&mut client)
            .iter()
            .all(|d| d["range"]["start"]["line"] != 7)
    );
}

#[test]
fn jai_notifications_go_only_to_a_client_that_opted_in() {
    for caps in [HELIX, ZED] {
        let caps: Value = serde_json::from_str(caps).unwrap();
        let mut plain = Client::start(caps.clone(), json!({}));

        plain.settle();
        assert!(
            plain
                .methods("notification")
                .iter()
                .all(|m| !m.starts_with("jai/")),
            "{:?}",
            plain.methods("notification")
        );

        let opted = Client::start(caps, json!({"programStatus": true}));

        assert!(
            opted
                .methods("notification")
                .contains(&"jai/programs".into())
        );
    }
}
