//! Real generic instances across workspace programs, without editor sketches.
use std::path::Path;

use jai_language_server::TextChange;
use serde_json::{Value, json};
use test_support::lsp::server::{Doc, Lens, Server, Setup};
use test_support::lsp::{uri_of, virtual_session};

const GENERIC: &str = "identity :: (x: $T) -> T { return x; }\nunused :: (x:$T) { identity(x); }\n";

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
fn closed_workspace_callers_outside_the_library_tree_are_merged_and_cached() {
    let files = [
        (
            "/workspace/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\",\"c.jai\",\"d.jai\"]\nimport-path=[\"/shared\"]\n",
        ),
        (
            "/workspace/a.jai",
            "L :: #import \"Lib\"; main :: () { x:u8; L.identity(x); L.identity(x); }",
        ),
        (
            "/workspace/b.jai",
            "L :: #import \"Lib\"; main :: () { x:u16; L.identity(x); }",
        ),
        (
            "/workspace/c.jai",
            "L :: #import \"Lib\"; main :: () { x:u32; L.identity(x); }",
        ),
        (
            "/workspace/d.jai",
            "L :: #import \"Lib\"; main :: () { x:u64; L.identity(x); }",
        ),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut s = virtual_session(&files, &["/shared"], None);

    s.set_workspace_folders(vec!["/workspace".into()]);
    let uri = uri_of(Path::new("/shared/Lib/module.jai"));

    s.open(uri.clone(), 1, GENERIC.into()).unwrap();
    let lenses = s.code_lenses(&uri).unwrap();
    let at = lenses[0].range.start;

    assert_eq!(
        s.polymorphs(&uri, at),
        ["T = u16", "T = u32", "T = u64", "T = u8"]
    );
    assert_eq!(lenses[1].command.title, "no polymorphs yet");
    let before = s.compile_counts();

    assert!(before.0 >= 4);

    for _ in 0..3 {
        assert_eq!(s.polymorphs(&uri, at).len(), 4);
    }

    assert_eq!(
        before,
        s.compile_counts(),
        "summaries must survive compiler eviction"
    );
    let caller = uri_of(Path::new("/workspace/a.jai"));

    s.open(caller.clone(), 1, files[1].1.into()).unwrap();
    s.polymorphs(&uri, at);
    let before = s.compile_counts().0;

    s.change(
        &caller,
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: "L :: #import \"Lib\"; main :: () { x:s32; L.identity(x); }".into(),
        }],
    )
    .unwrap();
    assert_eq!(
        s.polymorphs(&uri, at),
        ["T = s32", "T = u16", "T = u32", "T = u64"]
    );
    assert_eq!(
        s.compile_counts().0,
        before + 1,
        "only the changed caller program recompiles"
    );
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
fn all_child_workspaces_of_a_build_contribute() {
    let lib = GENERIC;
    let build = "#import \"Compiler\"; #run { set_build_options_dc(.{do_output=false}); for 0..1 { w:=compiler_create_workspace(\"child\"); o:=get_build_options(w); o.output_type=.NO_OUTPUT; set_build_options(o,w); add_build_string(\"generated_marker :: 42;\",w); if it==0 add_build_file(\"a.jai\",w); else add_build_file(\"b.jai\",w); } }";
    let a =
        "L :: #import \"Lib\"; main :: () {#assert generated_marker==42; x:u32; L.identity(x);}";
    let b =
        "L :: #import \"Lib\"; main :: () {#assert generated_marker==42; x:u64; L.identity(x);}";
    let dir = test_support::lsp::project(
        "poly-build",
        &[
            ("z-build.jai", build),
            (
                "jacket.toml",
                "[project]\nentry=[\"a.jai\",\"b.jai\",\"z-build.jai\"]",
            ),
            ("a.jai", a),
            ("b.jai", b),
            ("modules/Lib/module.jai", lib),
        ],
    );
    let mut s = jai_language_server::Session::new(
        jai_language_server::Limits::default(),
        test_support::lsp::modules_environment(None),
    );

    s.set_workspace_folders(vec![dir.to_path_buf()]);
    let uri = uri_of(&dir.join("modules/Lib/module.jai"));

    s.open(uri.clone(), 1, lib.into()).unwrap();
    let lenses = s.code_lenses(&uri).unwrap();
    let values = s.polymorphs(&uri, lenses[0].range.start);

    assert_eq!(values, ["T = u32", "T = u64"], "{lenses:?}");
    assert!(
        !lenses[0].command.title.contains("incomplete"),
        "{lenses:?}"
    );
    let before = s.compile_counts();

    assert_eq!(
        before.0, 1,
        "only the build is compiled: the programs it builds are not compiled on their own"
    );
    s.code_lenses(&uri).unwrap();
    assert_eq!(s.compile_counts(), before);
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

#[test]
fn an_edit_recompiles_only_the_programs_that_read_it() {
    let only_a = "helper :: () -> u8 { return 1; }\n";
    let b_lib = "twice :: (x: $T) -> T { return x + x; }\n";
    let files = [
        (
            "/app/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\"]\nimport-path=[\"/shared\"]\n",
        ),
        (
            "/app/a.jai",
            "L :: #import \"Lib\"; #load \"only_a.jai\"; main :: () { L.identity(helper()); }",
        ),
        (
            "/app/b.jai",
            "L :: #import \"Lib\"; #load \"b_lib.jai\"; main :: () { x:u16; L.identity(x); twice(x); }",
        ),
        ("/app/only_a.jai", only_a),
        ("/app/b_lib.jai", b_lib),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut s = virtual_session(&files, &["/shared"], None);

    s.set_workspace_folders(vec!["/app".into()]);
    let lib = uri_of(Path::new("/shared/Lib/module.jai"));
    let a_file = uri_of(Path::new("/app/only_a.jai"));
    let b_file = uri_of(Path::new("/app/b_lib.jai"));

    s.open(lib.clone(), 1, GENERIC.into()).unwrap();
    s.open(a_file.clone(), 1, only_a.into()).unwrap();
    s.open(b_file.clone(), 1, b_lib.into()).unwrap();
    let identity = s.code_lenses(&lib).unwrap()[0].range.start;

    assert_eq!(s.polymorphs(&lib, identity), ["T = u16", "T = u8"]);
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(lenses[0].command.title, "1 polymorph: T = u16");
    let before = s.compile_counts().0;
    let edit = |s: &mut jai_language_server::Session, version, text: &str| {
        s.change(
            &a_file,
            version,
            &[TextChange {
                range: None,
                range_length: None,
                text: text.into(),
            }],
        )
        .unwrap();
    };

    edit(&mut s, 2, "helper :: () -> u32 { return 1; }\n");
    // b.jai never read only_a.jai, and a.jai never read b_lib.jai: nothing compiles, and the
    // answer says a.jai's part is not known yet.
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(
        s.compile_counts().0,
        before,
        "no program compiles for b_lib.jai"
    );
    assert_eq!(
        lenses[0].command.title,
        "1 polymorph: T = u16 (analysis incomplete)"
    );
    assert!(s.has_background_work());
    // The library is read by both, but only a.jai changed: one compile.
    assert_eq!(s.polymorphs(&lib, identity), ["T = u16", "T = u32"]);
    assert_eq!(s.compile_counts().0, before + 1, "b.jai is not recompiled");
    // Recompiling a.jai for the library answered the work that was waiting.
    assert!(!s.background_work());
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(lenses[0].command.title, "1 polymorph: T = u16");
    assert_eq!(s.compile_counts().0, before + 1);
    // Left for later, the stale program compiles in the background, once.
    edit(&mut s, 3, "helper :: () -> s8 { return 1; }\n");
    let lenses = s.code_lenses(&b_file).unwrap();

    assert!(lenses[0].command.title.ends_with("(analysis incomplete)"));
    assert!(s.background_work());
    assert!(!s.background_work());
    assert_eq!(s.compile_counts().0, before + 2);
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(lenses[0].command.title, "1 polymorph: T = u16");
    assert_eq!(s.polymorphs(&lib, identity), ["T = s8", "T = u16"]);
    assert_eq!(s.compile_counts().0, before + 2);
}

#[test]
fn lens_compiles_keep_the_open_programs_analyses() {
    let files = [
        (
            "/app/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\",\"c.jai\"]\nimport-path=[\"/shared\"]\n",
        ),
        (
            "/app/a.jai",
            "L :: #import \"Lib\"; main :: () { x:u8; L.identity(x); }",
        ),
        (
            "/app/b.jai",
            "L :: #import \"Lib\"; main :: () { x:u16; L.identity(x); }",
        ),
        (
            "/app/c.jai",
            "L :: #import \"Lib\"; main :: () { x:u32; L.identity(x); }",
        ),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut s = virtual_session(&files, &["/shared"], None);

    s.set_workspace_folders(vec!["/app".into()]);
    let a = uri_of(Path::new("/app/a.jai"));
    let lib = uri_of(Path::new("/shared/Lib/module.jai"));

    s.open(a.clone(), 1, files[1].1.into()).unwrap();
    s.open(lib.clone(), 1, GENERIC.into()).unwrap();
    s.diagnostics(&a).unwrap();
    let at = s.code_lenses(&lib).unwrap()[0].range.start;

    assert_eq!(s.polymorphs(&lib, at), ["T = u16", "T = u32", "T = u8"]);
    let before = s.compile_counts().0;

    s.diagnostics(&a).unwrap();
    assert_eq!(
        s.compile_counts().0,
        before,
        "a.jai's analysis was not evicted"
    );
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
