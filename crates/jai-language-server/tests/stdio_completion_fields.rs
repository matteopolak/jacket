#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio, in a project folder, answering an explicit completion
//! (`triggerKind: Invoked`, no prefix) after edits typed the way a user types: the fields of a
//! struct literal that are not set yet, and the parameters of a call that are not given yet.
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use test_support::lsp::stdio::Server;
use test_support::lsp::uri_of;

const BUILD: &str = r#"#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("fields");
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
}

#run build();
"#;

const MAIN: &str =
    "#import \"Basic\";\n#load \"tour/navigation.jai\";\n\nmain :: () {\n    demo();\n}\n";

const SCRATCH: &str = "#import \"Basic\";\n\nFruit :: enum {\n    APPLE;\n    PEAR;\n}\n\nBasket :: struct {\n    owner: string;\n    fruit: Fruit;\n    count: int;\n    kilos: float;\n}\n\nweigh :: (basket: Basket, tare := 0.5) -> float {\n    return basket.kilos - tare;\n}\n\nscratch :: () {\n    basket := Basket.{ owner = \"me\", fruit = Fruit.APPLE };\n    other := Basket.{ owner = \"you\", basket };\n    weight := weigh(basket);\n}\n";

const NAVIGATION: &str = "Animal :: struct {\n    name: string;\n    legs: int;\n}\n\nDog :: struct {\n    #as using animal: Animal;\n    good: bool;\n}\n\nPuppy :: struct {\n    #as using dog: Dog;\n    age_weeks: int;\n}\n\ndemo :: () {\n    puppy := Puppy.{ name = \"Rex\" };\n}\n";

/// An editor session over a project folder holding the files above.
struct Editor {
    server: Server,
    _dir: test_support::TempDir,
}

impl Editor {
    fn open(file: &str, text: &str) -> (Editor, String) {
        let dir = test_support::TempDir::new("jailsp-stdio-fields");
        let root = dir.path();

        std::fs::write(
            root.join("jacket.toml"),
            "[project]\nentry = [\"build.jai\"]\n",
        )
        .unwrap();
        std::fs::write(root.join("build.jai"), BUILD).unwrap();
        std::fs::write(root.join("main.jai"), MAIN).unwrap();
        std::fs::create_dir_all(root.join("scratch")).unwrap();
        std::fs::create_dir_all(root.join("tour")).unwrap();
        std::fs::write(root.join("scratch/scratch.jai"), SCRATCH).unwrap();
        std::fs::write(root.join("tour/navigation.jai"), NAVIGATION).unwrap();

        let uri = uri_of(&root.join(file));
        let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));

        server.initialize_within(
            Duration::from_secs(30),
            json!({
                "workspaceFolders": [{"uri": uri_of(root).as_str(), "name": "w"}],
                "initializationOptions": {"programStatus": true},
                "capabilities": {}}),
        );
        server.open(uri.as_str(), text);

        let editor = Editor {
            server,
            _dir: dir,
        };

        editor.until_checked();

        (editor, uri.as_str().to_owned())
    }

    /// Waits for the server to say it has finished checking the project, whatever the build's
    /// speed: it sends `jai/programs` with `checking` false when no program is left to check.
    fn until_checked(&self) {
        self.server
            .wait_within(Duration::from_mins(30), "the project checked", checked);
    }

    /// Types `text` at the position, as one edit.
    fn type_at(&mut self, uri: &str, version: i32, line: u32, character: u32, text: &str) {
        self.server.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{
                "range": {"start": {"line": line, "character": character},
                          "end": {"line": line, "character": character}},
                "text": text}]}),
        );
    }

    /// Asks for an explicit completion at the position and returns the request's id.
    fn ask_completion(&self, uri: &str, line: u32, character: u32) -> i64 {
        self.server.send_request(
            "textDocument/completion",
            json!({"textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
                "context": {"triggerKind": 1}}),
        )
    }

    /// The labels of an explicit completion at the position, asked again each time the server
    /// has finished a check, until `done` accepts them or the time is up.
    fn labels_until(
        &self,
        uri: &str,
        line: u32,
        character: u32,
        done: impl Fn(&[String]) -> bool,
    ) -> Vec<String> {
        let mut labels = Vec::new();
        // The edit is checked on its own: the first check of the project is over by now.
        let deadline = Instant::now() + Duration::from_secs(180);

        while Instant::now() < deadline {
            self.server.discard_received();
            let id = self.ask_completion(uri, line, character);
            let Some(result) = self.server.try_answer_within(Duration::from_secs(30), id) else {
                continue;
            };
            let items = result.get("items").unwrap_or(&result);

            labels = items
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["label"].as_str().map(str::to_owned))
                .collect();

            if done(&labels) {
                break;
            }

            // Asked again every so often, checked or not.
            self.server
                .try_wait_within(Duration::from_millis(500), "the edit checked", checked);
        }

        labels
    }
}

/// Whether `message` says that no program is left to check.
fn checked(message: &Value) -> bool {
    message["method"] == "jai/programs" && message["params"]["checking"] == false
}

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines().position(|l| l.contains(needle)).unwrap() as u32
}

fn column_after(text: &str, line: u32, needle: &str) -> u32 {
    let l = text.lines().nth(line as usize).unwrap();

    (l.find(needle).unwrap() + needle.len()) as u32
}

fn has(labels: &[String], name: &str) -> bool {
    labels.iter().any(|l| l == name)
}

#[test]
fn unset_fields_follow_a_comma_typed_before_a_positional_value() {
    let (mut editor, uri) = Editor::open("scratch/scratch.jai", SCRATCH);
    let line = line_of(SCRATCH, "other :=");
    let at = column_after(SCRATCH, line, "owner = \"you\",");

    // The user types a space after the comma, and asks.
    editor.type_at(&uri, 2, line, at, " ");

    let labels = editor.labels_until(&uri, line, at + 1, |l| has(l, "fruit"));

    assert!(
        has(&labels, "fruit") && has(&labels, "count") && has(&labels, "kilos"),
        "{labels:?}"
    );
    assert!(!has(&labels, "owner"), "{labels:?}");
}

#[test]
fn unset_fields_follow_a_comma_typed_at_the_end_of_a_literal() {
    let (mut editor, uri) = Editor::open("scratch/scratch.jai", SCRATCH);
    let line = line_of(SCRATCH, "basket :=");
    let at = column_after(SCRATCH, line, "Fruit.APPLE");

    editor.type_at(&uri, 2, line, at, ",");
    editor.type_at(&uri, 3, line, at + 1, " ");

    let labels = editor.labels_until(&uri, line, at + 2, |l| has(l, "count"));

    assert!(has(&labels, "count") && has(&labels, "kilos"), "{labels:?}");
    assert!(
        !has(&labels, "owner") && !has(&labels, "fruit"),
        "{labels:?}"
    );
}

#[test]
fn fields_reached_through_using_are_offered() {
    let (mut editor, uri) = Editor::open("tour/navigation.jai", NAVIGATION);
    let line = line_of(NAVIGATION, "puppy :=");
    let at = column_after(NAVIGATION, line, "name = \"Rex\"");

    editor.type_at(&uri, 2, line, at, ", ");

    let labels = editor.labels_until(&uri, line, at + 2, |l| has(l, "good"));

    for field in ["good", "age_weeks", "dog", "animal"] {
        assert!(has(&labels, field), "{field}: {labels:?}");
    }

    assert!(!has(&labels, "name"), "{labels:?}");
}

/// Requests stop the check under way so they are answered at once. A check stopped that way
/// must still finish while they keep coming, faster than it takes.
#[test]
fn diagnostics_arrive_while_requests_keep_coming() {
    let (mut editor, uri) = Editor::open("tour/navigation.jai", NAVIGATION);
    let line = line_of(NAVIGATION, "puppy :=");

    editor.type_at(&uri, 2, line, 0, "    broken := no_such_name;\n");

    let deadline = Instant::now() + Duration::from_secs(120);
    let mut published = false;

    while !published && Instant::now() < deadline {
        let id = editor.ask_completion(&uri, line, 4);

        editor
            .server
            .try_wait_within(Duration::from_secs(30), "the completion's answer", |m| {
                published |= m["method"] == "textDocument/publishDiagnostics"
                    && m["params"]["diagnostics"]
                        .to_string()
                        .contains("no_such_name");
                let answered = m["id"] == id && m.get("method").is_none();

                assert!(!answered || m.get("error").is_none(), "{m}");
                answered
            });
    }

    assert!(published, "the edit's error was never published");
}

#[test]
fn a_call_offers_the_parameters_not_given() {
    let (mut editor, uri) = Editor::open("scratch/scratch.jai", SCRATCH);
    let line = line_of(SCRATCH, "weight :=");
    let at = column_after(SCRATCH, line, "weigh(basket");

    editor.type_at(&uri, 2, line, at, ", ");

    let labels = editor.labels_until(&uri, line, at + 2, |l| has(l, "tare"));

    assert!(has(&labels, "tare"), "{labels:?}");
    assert_eq!(
        labels.first().map(String::as_str),
        Some("tare"),
        "{labels:?}"
    );
    assert!(has(&labels, "basket"), "{labels:?}");
}
