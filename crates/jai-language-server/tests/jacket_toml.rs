//! `jacket.toml` in the editor: its problems, key and path completion, hover, dependency hints,
//! and what a file that does not read does to the Jai files under it.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use jai_language_server::{
    DependencyRequest, DependencySource, DependencyStanding, DocumentUri, Position, Range, Session,
};
use test_support::lsp::server::{Completion, Doc, Expect, Server, Setup};
use test_support::lsp::text_in_range;

fn open(files: &[(&str, &str)], config: &str) -> (Server, Doc) {
    let mut all = files.to_vec();

    all.push(("jacket.toml", config));
    let mut server = Setup::stdlib().project(&all).start();
    let doc = server.open("jacket.toml", config);

    (server, doc)
}

/// The text each problem of `jacket.toml` is reported on, and what it says.
fn config_diagnostics(server: &mut Server, doc: &Doc) -> Vec<(String, String)> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "config")
        .map(|d| (text_in_range(doc.text(), d.range), d.message))
        .collect()
}

fn complete(config: &str, extra: &[(&str, &str)]) -> Completion {
    let (text, at) = test_support::lsp::cursor(config);
    let (mut server, doc) = open(extra, &text);

    server.completion(&doc, at)
}

#[test]
fn an_unknown_key_is_reported_at_the_key_with_the_nearest_known_one() {
    let (mut server, config) = open(&[], "[lint]\nmax-nestng = 3\n");
    let found = config_diagnostics(&mut server, &config);

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "max-nestng");
    assert!(
        found[0].1.contains("did you mean `lint.max-nesting`?"),
        "{found:?}"
    );
    let d = &server.diagnostics(&config)[0];

    assert_eq!(d.severity, 1, "{d:?}");
}

#[test]
fn a_value_of_the_wrong_type_and_a_bad_lint_rule_are_reported_where_they_are() {
    let (mut server, config) = open(&[], "[lint]\nmax-nesting = \"deep\"\n");

    assert_eq!(config_diagnostics(&mut server, &config)[0].0, "\"deep\"");
    let (mut server, config) = open(&[], "[lint.rules]\nunused_varible = \"deny\"\n");
    let found = config_diagnostics(&mut server, &config);

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unused_varible");
}

#[test]
fn a_valid_file_has_no_problems_and_fixing_one_clears_it() {
    let (mut server, mut config) = open(&[], "[lint]\nmax-nestng = 3\n");

    assert_eq!(config_diagnostics(&mut server, &config).len(), 1);
    server.replace(&mut config, "[lint]\nmax-nesting = 3\n");
    assert!(config_diagnostics(&mut server, &config).is_empty());
}

#[test]
fn the_problems_are_published_with_the_file() {
    let (mut server, config) = open(&[], "[lint]\nmax-nestng = 3\n");
    let _ = server.diagnostics(&config);
    let sent = server.take_messages();
    let published = sent
        .iter()
        .find(|m| {
            m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == config.uri()
        })
        .expect("the file is published");

    assert_eq!(published["params"]["version"], 1, "{published}");
    assert_eq!(
        published["params"]["diagnostics"].as_array().unwrap().len(),
        1,
        "{published}"
    );
}

#[test]
fn a_broken_file_stops_the_diagnostics_that_depend_on_it_until_it_is_fixed() {
    let source = "main :: () { x: int = \"text\"; }";
    let (mut server, mut config) = open(&[("main.jai", source)], "[lint]\nmax-nestng = 3\n");
    let main = server.open("main.jai", source);
    let checked = |server: &mut Server| server.diagnostics(&main).iter().any(|d| d.code == "check");

    assert!(
        !checked(&mut server),
        "the compile is off while the settings are wrong"
    );
    server.replace(&mut config, "[lint]\nmax-nesting = 3\n");
    server.save(&config);
    assert!(
        checked(&mut server),
        "fixed settings bring the compile back"
    );
}

#[test]
fn a_broken_file_does_not_hide_syntax_errors() {
    let (mut server, _config) = open(&[("main.jai", "")], "[lint]\nmax-nestng = 3\n");
    let main = server.open("main.jai", "main :: () {");
    let found = server.diagnostics(&main);

    assert!(found.iter().any(|d| d.code == "parser"), "{found:?}");
}

#[test]
fn a_broken_file_does_not_fall_back_to_default_lint_settings() {
    let source = "main :: () { x := 1; }";
    let (mut server, mut config) = open(&[("main.jai", source)], "[lint]\nmax-nestng = 3\n");
    let main = server.open("main.jai", source);
    let linted = |server: &mut Server| {
        server
            .diagnostics(&main)
            .iter()
            .any(|d| jaic::lints::resolve(&d.code).is_some())
    };

    assert!(!linted(&mut server));
    server.replace(&mut config, "[lint]\nmax-nesting = 3\n");
    server.save(&config);
    assert!(
        linted(&mut server),
        "the same file lints once the settings read"
    );
}

#[test]
fn keys_of_the_table_the_cursor_is_in_are_offered_with_their_description() {
    let items = complete("[lint]\nmax-|\n", &[]);

    assert!(items.labels().contains(&"max-nesting"));
    assert!(!items.labels().contains(&"entry"));
    let item = items.item("max-nesting");

    assert!(
        item.documentation
            .as_deref()
            .unwrap()
            .contains("excessive_nesting")
    );
}

#[test]
fn keys_already_written_are_not_offered_again() {
    let items = complete("[lint]\nmax-nesting = 3\nmax-|\n", &[]);

    assert!(!items.labels().contains(&"max-nesting"));
    assert!(items.labels().contains(&"max-arguments"));
}

#[test]
fn keys_are_offered_after_a_multibyte_character() {
    // Found by fuzzing: the word being completed starts after a character of two or more bytes.
    for config in [
        "\u{ff}\u{fe}|\n",
        "[lint]\n\u{a0}max-|\n",
        "[lint]\n\u{1f600}max-|\n",
    ] {
        let items = complete(config, &[]);

        assert!(!items.items.is_empty(), "{config:?}");
    }
}

#[test]
fn top_level_keys_are_the_tables() {
    let items = complete("|\n", &[]);

    assert!(items.labels().contains(&"lint"));
    assert!(items.labels().contains(&"dependencies"));
}

#[test]
fn table_headers_complete_the_table_names() {
    let items = complete("[li|]\n", &[]);

    assert!(items.labels().contains(&"lint"));
    assert!(items.labels().contains(&"lint.portability"));
    assert!(!items.labels().contains(&"project"));
}

#[test]
fn a_named_table_offers_the_keys_of_its_kind() {
    let items = complete("[dependencies.jaison]\n|\n", &[]);

    assert!(items.labels().contains(&"git"));
    assert!(items.labels().contains(&"min-release-age"));
    let items = complete("[dependencies]\njaison = { git = \"a/b\", | }\n", &[]);

    assert!(items.labels().contains(&"version"));
    assert!(!items.labels().contains(&"git"));
}

#[test]
fn build_profile_tables_are_checked_completed_and_described() {
    let items = complete("[prof|]\n", &[]);

    assert!(items.labels().contains(&"profile"));
    let items = complete("[profile.release]\ndebug-info = false\n|\n", &[]);

    assert!(items.labels().contains(&"opt-level"));
    assert!(items.labels().contains(&"jaic-flags"));
    assert!(!items.labels().contains(&"debug-info"));
    assert!(!items.labels().contains(&"jobs"));
    let (mut server, config) = open(&[], "[profile.lto]\ninherits = \"relase\"\nopt-levle = 3\n");
    let found = config_diagnostics(&mut server, &config);

    assert_eq!(found[0].0, "opt-levle");
    assert!(found[0].1.contains("did you mean `profile.lto.opt-level`?"));
    let (mut server, config) = open(&[], "[profile.lto]\ninherits = \"relase\"\n");
    let found = config_diagnostics(&mut server, &config);

    assert_eq!(found[0].0, "inherits");
    assert!(found[0].1.contains("did you mean `release`?"), "{found:?}");
    let mut hover = |cursor: &str| server.hover(&config, cursor).text;

    assert!(hover("inh|erits").contains("starts from"));
    assert!(hover("[pr|ofile").contains("built in"));
}

#[test]
fn entries_are_completed_from_the_jai_files_of_the_project() {
    let items = complete(
        "[project]\nentry = [\"ma|\"]\n",
        &[("main.jai", ""), ("first.jai", ""), ("notes.txt", "")],
    );

    assert!(items.labels().contains(&"main.jai"));
    assert!(items.labels().contains(&"first.jai"));
    assert!(!items.labels().contains(&"notes.txt"));
}

#[test]
fn a_package_module_is_completed_from_the_folders_that_hold_module_jai() {
    let items = complete(
        "[package]\nmodule = \"|\"\n",
        &[("Parser/module.jai", ""), ("docs/readme.md", "")], // repo-paths: fixture
    );

    assert!(items.labels().contains(&"Parser"));
    assert!(!items.labels().contains(&"notes"));
}

#[test]
fn import_paths_are_completed_from_folders() {
    let items = complete(
        "[project]\nimport-path = [\"|\"]\n",
        &[("modules/Parser/module.jai", "")],
    );

    assert!(items.labels().contains(&"modules"));
}

#[test]
fn a_key_is_described_on_hover_and_so_is_its_table() {
    let (mut server, config) = open(&[], "[lint]\nmax-nesting = 3\n");
    let key = server.hover(&config, "max|-nesting");

    key.check(&[Expect::Has("excessive_nesting")]);
    assert_eq!(key.range, config.range("|max-nesting|"));
    let table = server.hover(&config, "[l|int]");

    table.check(&[Expect::Has("jailint")]);
    assert!(server.try_hover(&config, "= |3").is_none());
}

#[derive(Default)]
struct Fake {
    known: RefCell<Option<DependencyStanding>>,
    asked: RefCell<Vec<String>>,
    arrived: RefCell<bool>,
}

impl DependencySource for Fake {
    fn lookup(&self, request: &DependencyRequest) -> Option<DependencyStanding> {
        self.asked.borrow_mut().push(request.name.clone());
        self.known.borrow().clone()
    }

    fn waiting(&self) -> bool {
        self.known.borrow().is_none()
    }

    fn take_arrivals(&self) -> bool {
        std::mem::take(&mut *self.arrived.borrow_mut())
    }
}

const DEPENDENCIES: &str =
    "[dependencies]\njaison = { git = \"someone/jaison\", version = \"^1.2\" }\n";

fn session_hints(s: &Session, uri: &DocumentUri) -> Vec<(u32, String)> {
    let all = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: 99,
            character: 0,
        },
    };

    s.inlay_hints(uri, all)
        .unwrap()
        .into_iter()
        .map(|h| (h.position.line, h.label))
        .collect()
}

fn hints(server: &mut Server, doc: &Doc) -> Vec<(u32, String)> {
    server
        .inlay_hints(doc)
        .into_iter()
        .map(|(at, label)| (at.line, label))
        .collect()
}

/// A [`Session`] on a project of only `jacket.toml`, for what the server's transport asks about
/// its dependency lookups and a client cannot.
fn dependency_session(config: &str) -> (test_support::TempDir, Session, DocumentUri) {
    let dir = test_support::lsp::project("jacket-toml", &[("jacket.toml", config)]);
    let mut s = test_support::lsp::workspace_session(&dir);
    let uri = test_support::lsp::uri_of(&dir.join("jacket.toml"));

    s.open(uri.clone(), 1, config.into()).unwrap();
    (dir, s, uri)
}

#[test]
fn a_dependency_shows_its_pin_a_newer_release_and_one_still_waiting() {
    let (_dir, mut s, uri) = dependency_session(DEPENDENCIES);
    let source = Rc::new(Fake::default());

    s.set_dependency_source(source.clone());
    assert!(
        session_hints(&s, &uri).is_empty(),
        "nothing is known until the lookup is back"
    );
    assert_eq!(*source.asked.borrow(), ["jaison"]);
    assert!(s.dependency_lookups_waiting());
    *source.known.borrow_mut() = Some(DependencyStanding {
        pinned: Some("v1.2.0".into()),
        newer: Some("v1.4.0".into()),
        waiting: Some(("v1.5.0".into(), "3 days".into())),
        problem: None,
    });
    assert_eq!(
        session_hints(&s, &uri),
        [
            (1, "pinned v1.2.0".to_string()),
            (1, "v1.4.0 available".to_string()),
            (1, "v1.5.0 in 3 days".to_string()),
        ]
    );
}

#[test]
fn a_table_dependency_is_hinted_on_its_header() {
    let (mut server, config) = open(&[], "[dependencies.jaison]\ngit = \"someone/jaison\"\n");
    let source = Rc::new(Fake::default());

    *source.known.borrow_mut() = Some(DependencyStanding {
        pinned: Some("v1.2.0".into()),
        ..DependencyStanding::default()
    });
    server.set_dependency_source(source);
    assert_eq!(
        hints(&mut server, &config),
        [(0, "pinned v1.2.0".to_string())]
    );
}

#[test]
fn an_arrived_lookup_asks_for_the_hints_again() {
    let (_dir, mut s, _uri) = dependency_session(DEPENDENCIES);
    let source = Rc::new(Fake::default());

    s.set_dependency_source(source.clone());
    assert!(!s.take_dependency_arrivals());
    *source.arrived.borrow_mut() = true;
    assert!(s.take_dependency_arrivals());
    assert!(!s.take_dependency_arrivals());
}

#[test]
fn a_file_that_does_not_read_gets_no_dependency_lookups() {
    let (mut server, config) = open(&[], "[dependencies]\njaison = { gitt = \"a/b\" }\n");
    let source = Rc::new(Fake::default());

    server.set_dependency_source(source.clone());
    assert!(hints(&mut server, &config).is_empty());
    assert!(source.asked.borrow().is_empty());
}

#[test]
fn the_request_carries_the_project_folder_and_the_entry() {
    let dir = test_support::lsp::project("jacket-toml", &[("jacket.toml", DEPENDENCIES)]);
    let mut server = Setup::stdlib().workspace_at(&dir).start();
    let config = server.open("jacket.toml", DEPENDENCIES);

    struct Records(RefCell<Vec<(std::path::PathBuf, Option<String>)>>);

    impl DependencySource for Records {
        fn lookup(&self, request: &DependencyRequest) -> Option<DependencyStanding> {
            self.0
                .borrow_mut()
                .push((request.dir.clone(), request.entry.version.clone()));
            None
        }

        fn waiting(&self) -> bool {
            false
        }

        fn take_arrivals(&self) -> bool {
            false
        }
    }

    let records = Rc::new(Records(RefCell::default()));

    server.set_dependency_source(records.clone());
    hints(&mut server, &config);
    let seen = records.0.borrow();

    assert_eq!(seen[0].1.as_deref(), Some("^1.2"));
    assert!(Path::new(&seen[0].0).ends_with(dir.file_name().unwrap()));
}

#[cfg(feature = "dependency-hints")]
#[test]
fn a_live_lookup_answers_at_once_and_announces_what_it_found() {
    use jai_language_server::manifest::live::Live;
    // A folder that is no repository: the lookup fails at its first git call, offline.
    let dir = test_support::lsp::project("live-dependencies", &[]);
    let live = Live::default();
    let request = DependencyRequest {
        dir: dir.to_path_buf(),
        name: "jaison".into(),
        entry: jacket_config::Dependency {
            git: "someone/jaison".into(),
            version: Some("^1".into()),
            ..jacket_config::Dependency::default()
        },
        resolver: jacket_config::Resolver::default(),
    };

    assert_eq!(
        live.lookup(&request),
        None,
        "the first look starts the fetch"
    );
    let started = std::time::Instant::now();

    while !live.take_arrivals() {
        assert!(
            started.elapsed().as_secs() < 30,
            "the lookup never finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    assert!(!live.waiting());
    let found = live.lookup(&request).expect("the answer is kept");

    assert!(found.problem.is_some(), "{found:?}");
    assert!(!live.take_arrivals(), "a kept answer starts no new fetch");
}

/// The client sends an open `jacket.toml` every request its document selector registers;
/// those the file has no answer for get an empty one, not an error.
#[test]
fn requests_a_config_file_has_no_answer_for_reply_empty() {
    use jai_language_server::{JsonSession, Limits};
    use serde_json::{Value, json};

    let mut s = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());
    let mut send = |message: Value| -> Vec<Value> {
        s.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };

    send(
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "capabilities": {} } }),
    );
    send(json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
    let uri = "file:///jacket-toml-requests/jacket.toml";

    send(
        json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": { "textDocument": {
        "uri": uri, "languageId": "toml", "version": 1, "text": "[lint]\nmax-nesting = 3\n" } } }),
    );
    let document = json!({ "uri": uri });
    let range =
        json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 1, "character": 0 } });
    let requests = [
        (
            "textDocument/documentSymbol",
            json!({ "textDocument": document }),
        ),
        (
            "textDocument/foldingRange",
            json!({ "textDocument": document }),
        ),
        (
            "textDocument/semanticTokens/full",
            json!({ "textDocument": document }),
        ),
        (
            "textDocument/semanticTokens/range",
            json!({ "textDocument": document, "range": range }),
        ),
        ("textDocument/codeLens", json!({ "textDocument": document })),
        (
            "textDocument/documentLink",
            json!({ "textDocument": document }),
        ),
        (
            "textDocument/codeAction",
            json!({ "textDocument": document, "range": range, "context": { "diagnostics": [] } }),
        ),
    ];

    for (id, (method, params)) in (2..).zip(requests) {
        let replies =
            send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let reply = replies.iter().find(|m| m["id"] == json!(id)).unwrap();

        assert!(reply.get("error").is_none(), "{method}: {reply}");
        assert_eq!(reply["result"], Value::Null, "{method}");
    }
}
