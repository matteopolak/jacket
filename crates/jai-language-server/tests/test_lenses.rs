//! "Run test" and "Debug test" lenses over `@test` procedures.
use std::sync::Arc;

use jai_language_server::{Environment, JsonSession, Limits};
use jaic::sema::{Options, VirtualFs};
use serde_json::{Value, json};
use test_support::lsp::server::{Cursor, Lens, Setup};

const TESTS: &str = r#"#import "Extensions/Testing";

helper :: () {}

adds :: () {
    expect(1 + 1 == 2);
} @test

holds :: (n: s64) {
    expect(n > 0);
} @property(20) @test

builds :: () {
} @compile_time @test

squares :: (n: s64) {
} @test @cases(s64.[1, 2])

timing :: (b: *Bench) {
} @bench

waits :: () {
} @test @slow
"#;

/// The lenses of `file`, in a file system holding only `files` (absolute path, text), without
/// the runtime support or stack traces.
fn lenses(files: &[(&str, &str)], file: &str) -> Vec<Lens> {
    let mut fs = VirtualFs::default();

    for (path, text) in files {
        fs.insert(path, text.as_bytes());
    }

    let environment = Environment {
        services: None,
        fs: Arc::new(fs),
        options: Arc::new(|_| {
            let mut options = Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            options.preload = None;
            options
        }),
    };
    let text = files.iter().find(|(path, _)| *path == file).unwrap().1;
    let mut server = Setup::environment(environment).start();
    let doc = server.open(file, text);

    server.code_lenses(&doc)
}

const PROJECT: [(&str, &str); 2] = [
    ("/proj/jacket.toml", "[project]\n"),
    ("/proj/tests/strings.jai", TESTS),
];

#[test]
fn each_test_gets_a_run_and_a_debug_lens() {
    let found = lenses(&PROJECT, "/proj/tests/strings.jai");
    let summary: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|l| {
            (
                l.title.as_str(),
                l.arguments[0]["name"].as_str().unwrap(),
                l.arguments[0]["kind"].as_str().unwrap(),
            )
        })
        .collect();

    assert_eq!(
        summary,
        [
            ("Run test", "adds", "unit"),
            ("Debug test", "adds", "unit"),
            ("Run test", "holds", "property"),
            ("Debug test", "holds", "property"),
            ("Run test", "builds", "compile_time"),
            ("Debug test", "builds", "compile_time"),
            ("Run test", "squares", "cases"),
            ("Debug test", "squares", "cases"),
            ("Run test", "waits", "unit"),
            ("Debug test", "waits", "unit"),
        ],
        "helpers and @bench get none"
    );
    assert_eq!(found[0].command, "jai.runTest");
    assert_eq!(found[1].command, "jai.debugTest");
    assert_eq!(found[0].range.start, "adds ::".position(TESTS));
}

#[test]
fn the_argument_names_the_file_roots_and_the_selecting_filter() {
    let found = lenses(&PROJECT, "/proj/tests/strings.jai");
    let argument = &found[0].arguments[0];

    assert_eq!(argument["file"], "/proj/tests/strings.jai");
    assert_eq!(argument["projectRoot"], "/proj");
    assert_eq!(argument["testRoot"], "/proj");
    assert_eq!(
        argument["filter"],
        json!(["-E", "test(=adds) and file(tests/strings.jai)"])
    );
}

#[test]
fn a_path_a_filter_expression_cannot_hold_selects_by_name() {
    let files = [
        ("/proj/jacket.toml", ""),
        ("/proj/tests/a(b).jai", "f :: () {} @test"),
    ];
    let found = lenses(&files, "/proj/tests/a(b).jai");

    assert_eq!(found[0].arguments[0]["filter"], json!(["--exact", "f"]));
}

#[test]
fn a_module_inside_the_project_runs_from_the_project_with_its_own_test_root() {
    let files = [
        ("/proj/jacket.toml", ""),
        ("/proj/lib/Sort/tests/order.jai", "sorted :: () {} @test"),
    ];
    let found = lenses(&files, "/proj/lib/Sort/tests/order.jai");
    let argument = &found[0].arguments[0];

    assert_eq!(argument["projectRoot"], "/proj");
    assert_eq!(argument["testRoot"], "/proj/lib/Sort");
    assert_eq!(
        argument["filter"],
        json!(["-E", "test(=sorted) and file(tests/order.jai)"])
    );
}

#[test]
fn a_test_beside_the_code_gets_both_lenses_and_a_project_relative_filter() {
    let files = [
        ("/proj/jacket.toml", ""),
        ("/proj/src/foo.jai", "adds :: () {} @test"),
        ("/proj/util/module.jai", "#load \"inner.jai\";"),
        ("/proj/util/inner.jai", "triples :: () {} @test"),
    ];

    for (file, name, filter) in [
        (
            "/proj/src/foo.jai",
            "adds",
            "test(=adds) and file(src/foo.jai)",
        ),
        (
            "/proj/util/inner.jai",
            "triples",
            "test(=triples) and file(util/inner.jai)",
        ),
    ] {
        let found = lenses(&files, file);
        let titles: Vec<&str> = found.iter().map(|l| l.title.as_str()).collect();
        let argument = &found[0].arguments[0];

        assert_eq!(titles, ["Run test", "Debug test"], "{file}");
        assert_eq!(argument["name"], name);
        assert_eq!(argument["projectRoot"], "/proj");
        assert!(argument["testRoot"].is_null(), "{file}");
        assert_eq!(argument["filter"], json!(["-E", filter]), "{file}");
    }
}

#[test]
fn a_file_without_tests_has_no_lenses() {
    let files = [("/proj/util.jai", "helper :: () {}\n")];

    assert!(lenses(&files, "/proj/util.jai").is_empty());
}

#[test]
fn the_setting_turns_the_lenses_off_and_asks_the_client_to_fetch_again() {
    let mut server = JsonSession::new(Limits::default(), test_support::lsp::lean_environment());
    let mut send = |message: Value| -> Vec<Value> {
        server
            .handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };

    send(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "capabilities": { "workspace": { "codeLens": { "refreshSupport": true } } } },
    }));
    send(json!({
        "jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///proj/tests/a.jai", "languageId": "jai", "version": 1,
            "text": "f :: () {} @test",
        } },
    }));
    let ask = |send: &mut dyn FnMut(Value) -> Vec<Value>, id: u64| {
        let reply = send(json!({
            "jsonrpc": "2.0", "id": id, "method": "textDocument/codeLens",
            "params": { "textDocument": { "uri": "file:///proj/tests/a.jai" } },
        }));
        // Notices the server has for the editor follow the reply.
        let reply = reply.iter().find(|m| m["id"] == id).expect("answered");

        reply["result"].as_array().expect("a list of lenses").len()
    };

    assert_eq!(ask(&mut send, 2), 2);
    let changed = send(json!({
        "jsonrpc": "2.0", "method": "workspace/didChangeConfiguration",
        "params": { "settings": { "jai": { "tests": { "codeLens": false } } } },
    }));

    assert!(
        changed
            .iter()
            .any(|m| m["method"] == "workspace/codeLens/refresh"),
        "{changed:?}"
    );
    assert_eq!(ask(&mut send, 3), 0);
}

const NOTES: &str = "adds :: () {} @test\nspeed :: (b: *Bench) {} @bench\nother :: () {} @slow\n";

#[test]
fn a_test_note_has_the_test_modifier_and_other_notes_do_not() {
    let (mut server, main) = Setup::lean().open(NOTES);
    let marked: Vec<(u32, u32, u32)> = server
        .semantic_tokens(&main)
        .iter()
        .filter(|t| t.has("test"))
        .map(|t| (t.position.line, t.position.character, t.length))
        .collect();

    assert_eq!(marked, [(0, 14, 5), (1, 24, 6)], "{NOTES}");
    assert!(jai_language_server::TOKEN_MODIFIERS.contains(&"test"));
}

#[test]
fn hovering_a_test_note_says_what_runs_it() {
    let (mut server, main) = Setup::lean().open(NOTES);
    let mut hover = |cursor: &str| server.try_hover(&main, cursor).map(|h| h.text);
    let test = hover("@|test").expect("a hover over @test");
    let bench = hover("@|bench").expect("a hover over @bench");

    assert!(test.contains("jacket test"), "{test}");
    assert!(test.contains("<name>"), "{test}");
    assert!(bench.contains("jacket bench"), "{bench}");
    assert!(hover("@|slow").is_none_or(|h| !h.contains("jacket test")));
}
