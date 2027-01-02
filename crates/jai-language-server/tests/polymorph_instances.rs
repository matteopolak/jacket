//! Real generic instances across workspace programs, without editor sketches.
use std::path::Path;

use serde_json::{Value, json};
use test_support::lsp::server::{Doc, Lens, Server, Setup};
use test_support::lsp::uri_of;

pub(crate) const GENERIC: &str =
    "identity :: (x: $T) -> T { return x; }\nunused :: (x:$T) { identity(x); }\n";

/// A server over an in-memory file system holding `files`, with `folder` as the workspace.
fn in_memory(files: &[(&str, &str)], import_paths: &[&str], folder: Option<&str>) -> Server {
    let mut setup = Setup::in_memory(files, import_paths);

    if let Some(folder) = folder {
        setup = setup.workspace_at(Path::new(folder));
    }

    setup.start()
}

fn command_strings(value: &Value) -> Vec<String> {
    serde_json::from_value(value.clone()).unwrap_or_else(|error| panic!("{error}: {value}"))
}

/// The instances the command of `lens` lists.
fn polymorphs(server: &mut Server, lens: &Lens) -> Vec<String> {
    command_strings(&server.execute(&lens.command, &json!(lens.arguments)))
}

/// The instances of the procedure declared at the start of `doc`.
fn polymorphs_at_start(server: &mut Server, doc: &Doc) -> Vec<String> {
    let at = json!([{ "uri": doc.uri(), "position": { "line": 0, "character": 0 } }]);

    command_strings(&server.execute("jai.showPolymorphs", &at))
}


#[test]
fn sketch_instances_and_rejected_overloads_do_not_count() {
    let text = "pick :: (x:$T) -> T { return x; }\npick :: (x:u32) -> u32 { return x; }\nwrap1 :: (x:$T) {pick(x);}\nwrap2 :: (x:$T) {pick(x);}\nmain :: () {x:u32; pick(x);}";
    let mut server = in_memory(&[("/app/main.jai", text)], &[], None);
    let main = server.open("/app/main.jai", text);
    let lenses = server.code_lenses(&main);

    assert_eq!(lenses[0].title, "no polymorphs yet");
}

#[test]
fn nominal_types_with_the_same_name_are_not_deduplicated_by_display() {
    let files = [
        (
            "/app/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\",\"c.jai\"]",
        ),
        (
            "/app/a.jai",
            "L :: #import \"Lib\"; T :: struct {x:u32;} main :: () {x:T; L.identity(x);}",
        ),
        (
            "/app/b.jai",
            "L :: #import \"Lib\"; T :: struct {x:u32;} main :: () {x:T; L.identity(x);}",
        ),
        (
            "/app/c.jai",
            "L :: #import \"Lib\"; T :: struct {x:u64;} main :: () {x:T; L.identity(x);}",
        ),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut server = in_memory(&files, &["/shared"], Some("/app"));
    let lib = server.open("/shared/Lib/module.jai", GENERIC);
    let values = polymorphs_at_start(&mut server, &lib);

    assert_eq!(
        values.len(),
        3,
        "these are three real nominal types: {values:?}"
    );

    for path in ["a.jai", "b.jai", "c.jai"] {
        assert!(
            values
                .iter()
                .any(|v| v.starts_with("T = T [") && v.contains(path)),
            "{values:?}"
        );
    }
}

#[test]
fn baked_values_and_many_instantiations_are_not_truncated() {
    let lib = "baked :: ($N:s64) -> s64 {return N;}";
    let calls = (0..48)
        .map(|n| format!("L.baked({n});"))
        .collect::<String>();
    let main = format!("L :: #import \"Lib\"; main :: () {{{calls}}}");
    let mut server = in_memory(
        &[("/app/main.jai", &main), ("/shared/Lib/module.jai", lib)],
        &["/shared"],
        Some("/app"),
    );
    let doc = server.open("/shared/Lib/module.jai", lib);
    let values = polymorphs_at_start(&mut server, &doc);

    assert_eq!(values.len(), 48, "{values:?}");
    assert!(values.contains(&"N = 47".into()), "{values:?}");
    let title = &server.code_lenses(&doc)[0].title;

    assert!(title.starts_with("48 polymorphs:"), "{title}");
}

#[test]
fn partial_analysis_is_not_reported_as_zero_known_instances() {
    let text = "id :: (x:$T)->T {return x;} main :: () { missing(); }";
    let mut server = in_memory(&[("/app/main.jai", text)], &[], None);
    let main = server.open("/app/main.jai", text);
    let title = &server.code_lenses(&main)[0].title;

    assert!(title.contains("analysis incomplete"), "{title}");
}

#[test]
fn shared_nominal_types_deduplicate_across_entry_programs() {
    let lib = "Item :: struct {x:u32;} identity :: (x:$T)->T {return x;}";
    let main = "L :: #import \"Lib\"; main :: () {x:L.Item; L.identity(x);}";
    let mut server = in_memory(
        &[
            ("/app/jacket.toml", "[project]\nentry=[\"a.jai\",\"b.jai\"]"),
            ("/app/a.jai", main),
            ("/app/b.jai", main),
            ("/shared/Lib/module.jai", lib),
        ],
        &["/shared"],
        Some("/app"),
    );
    let doc = server.open("/shared/Lib/module.jai", lib);
    let lens = server.code_lenses(&doc);

    assert_eq!(polymorphs(&mut server, &lens[0]), ["T = Item"]);
}

#[test]
fn stdlib_instances_include_closed_callers() {
    let dir = test_support::lsp::project(
        "poly-stdlib",
        &[(
            "main.jai",
            "#import \"Basic\"; main :: () {a:[..]u32; array_add(*a,1); b:[..]s64; array_add(*b,2);}",
        )],
    );
    let mut server = Setup::stdlib().workspace_at(&dir).start();
    let path = test_support::lsp::stdlib().join("Basic/arrays.jai");
    // Find the declaration in our own stdlib, independent of its implementation file name.
    let source = std::fs::read_to_string(&path).unwrap();
    let arrays = server.open(path.to_str().unwrap(), &source);
    let lenses = server.code_lenses(&arrays);
    let declaration = source
        .find("array_add :: (array: *[..] $T, item: T)")
        .unwrap();
    let line = source[..declaration]
        .bytes()
        .filter(|b| *b == b'\n')
        .count() as u32;
    let row = lenses
        .iter()
        .find(|l| l.range.start.line == line)
        .expect("array_add item overload");
    let values = polymorphs(&mut server, row);

    assert!(
        values.contains(&"T = u32".into()) && values.contains(&"T = s64".into()),
        "{values:?}"
    );
}


#[test]
fn nested_calls_preserve_parameterized_module_type_identity() {
    let lib = "#module_parameters (FLAG := true); Item :: struct {x:u32;} identity :: (x:$T)->T {return x;} wrap :: (x:$T)->T {return identity(x);}";
    let main = "A :: #import \"Lib\"; B :: #import \"Lib\"(FLAG=false); main :: () {a:A.Item; b:B.Item; A.wrap(a); B.wrap(b);}";
    let mut server = in_memory(
        &[("/app/main.jai", main), ("/shared/Lib/module.jai", lib)],
        &["/shared"],
        Some("/app"),
    );
    let doc = server.open("/shared/Lib/module.jai", lib);
    let lenses = server.code_lenses(&doc);

    assert_eq!(lenses.len(), 2);

    for lens in lenses {
        let values = polymorphs(&mut server, &lens);

        assert_eq!(
            values.len(),
            2,
            "nested calls are real, separate module instances: {values:?}"
        );
        assert!(
            values.iter().all(|v| v.contains("/shared/Lib/module.jai")),
            "{values:?}"
        );
        assert!(
            values.iter().any(|v| v.contains("FLAG = false")),
            "{values:?}"
        );
    }
}


/// Programs left for later compile while the server is idle, and the client is asked to fetch
/// the lenses again once they are done.
#[test]
fn background_summaries_refresh_code_lenses() {
    use jai_language_server::{JsonSession, Limits};
    use serde_json::{Value, json};
    let dir = test_support::lsp::project(
        "poly-background",
        &[
            ("jacket.toml", "[project]\nentry=[\"a.jai\",\"b.jai\"]\n"),
            ("a.jai", "#load \"only_a.jai\";\nmain :: () { helper(); }\n"),
            ("only_a.jai", "helper :: () {}\n"),
            (
                "b.jai",
                "#load \"b_lib.jai\";\nmain :: () { x: u16; twice(x); }\n",
            ),
            ("b_lib.jai", "twice :: (x: $T) -> T { return x + x; }\n"),
        ],
    );
    let mut s = JsonSession::new(Limits::default(), test_support::lsp::environment());
    let send = |s: &mut JsonSession, message: Value| -> Vec<Value> {
        s.handle_json(&message.to_string())
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    };
    let folder = uri_of(&dir);

    send(
        &mut s,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": { "workspace": { "codeLens": { "refreshSupport": true } } },
            "workspaceFolders": [{ "uri": folder.as_str(), "name": "app" }],
        } }),
    );
    let only_a = uri_of(&dir.join("only_a.jai"));
    let b_lib = uri_of(&dir.join("b_lib.jai"));

    for (uri, text) in [
        (&only_a, "helper :: () {}\n"),
        (&b_lib, "twice :: (x: $T) -> T { return x + x; }\n"),
    ] {
        send(
            &mut s,
            json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": { "textDocument": {
                "uri": uri.as_str(), "languageId": "jai", "version": 1, "text": text,
            } } }),
        );
    }

    let lenses = |s: &mut JsonSession, id: i32| {
        let out = send(
            s,
            json!({ "jsonrpc": "2.0", "id": id, "method": "textDocument/codeLens", "params": {
                "textDocument": { "uri": b_lib.as_str() },
            } }),
        );
        let reply = out.iter().find(|m| m["id"] == id).unwrap();

        reply["result"][0]["command"]["title"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    assert_eq!(lenses(&mut s, 2), "1 polymorph: T = u16");
    assert!(!s.has_background_work());
    send(
        &mut s,
        json!({ "jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": { "uri": only_a.as_str(), "version": 2 },
            "contentChanges": [{ "text": "helper :: () {}\nH :: #run 1;\n" }],
        } }),
    );
    assert_eq!(
        lenses(&mut s, 3),
        "1 polymorph: T = u16 (analysis incomplete)"
    );
    assert!(s.has_background_work());
    let messages: Vec<Value> = s
        .background_work()
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect();

    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["method"], "workspace/codeLens/refresh");
    assert!(!s.has_background_work());
    assert_eq!(lenses(&mut s, 4), "1 polymorph: T = u16");
}
