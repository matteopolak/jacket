//! Workspace trust: an untrusted workspace's compile-time code (`#run`, build metaprograms,
//! computed `#insert`) is never run, everything else keeps working, and granting trust runs
//! it and brings its results.
use std::path::Path;

use jai_language_server::{DiagnosticCode, DocumentUri, JsonSession, Limits, Position, Session};
use serde_json::{Value, json};
use test_support::lsp::server::{Doc, Expect::*, Server, Setup};
use test_support::lsp::{at, environment, open_file, project, uri_of};

fn hover_at(s: &Session, uri: &DocumentUri, text: &str, marker: &str) -> String {
    s.hover(uri, at(text, marker))
        .unwrap()
        .expect("hover")
        .contents
        .value
}

fn check_errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect()
}

/// `setup` over the folder `dir`, by a client that asks for diagnostics.
fn start(setup: Setup, dir: &Path) -> Server {
    setup
        .capabilities(json!({ "textDocument": { "diagnostic": {} } }))
        .workspace_at(dir)
        .start()
}

/// A server over `dir` with `file` of it open.
fn open_in(dir: &Path, file: &str) -> (Server, Doc) {
    let mut server = start(Setup::stdlib(), dir);
    let doc = server.open_disk(file);

    (server, doc)
}

/// The messages of the type checker's diagnostics of `doc`, without the hint the server adds
/// where each of their notes points.
fn checks(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .pull_diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check" && (d.severity != 4 || d.related.is_empty()))
        .map(|d| d.message)
        .collect()
}

/// A `#run` whose result is a visible number, a `#run` that is a statement of its own, and
/// code that does not depend on either.
const RUNS: &str = "#import \"Basic\";\n\
    compute :: () -> s64 {\n    print(\"computing\\n\");\n    return 6 * 7;\n}\n\
    ANSWER :: #run compute();\n\
    #run print(\"at compile time\\n\");\n\
    main :: () {\n    local := ANSWER + 1;\n    print(\"%\\n\", local);\n}\n\
    broken :: () {\n    wrong: s64 = \"text\";\n}\n";

#[test]
fn untrusted_runs_are_unknown_not_wrong_and_trust_brings_their_results() {
    let dir = project("runs", &[("main.jai", RUNS)]);
    let (mut s, uri, text) = open_file(&dir, "main.jai");

    // Trusted (the default): the `#run` ran.
    assert_eq!(
        check_errors(&s, &uri),
        vec!["type mismatch: expected `s64`, found `string`".to_string()]
    );
    let answer = hover_at(&s, &uri, &text, "ANSWER + 1");

    assert!(answer.contains("ANSWER : s64 : 42"), "{answer}");

    s.set_trusted(false);
    assert!(!s.trusted());
    // Nothing ran, and only the real error is reported: no error for `ANSWER`, `local`.
    let errors = check_errors(&s, &uri);

    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("mismatch") || errors[0].contains("text"),
        "{errors:?}"
    );
    let answer = hover_at(&s, &uri, &text, "ANSWER + 1");

    assert!(!answer.contains(": 42"), "{answer}");
    // Hover and go to definition on the code around the `#run` still work.
    let compute = hover_at(&s, &uri, &text, "compute();");

    assert!(compute.contains("compute"), "{compute}");
    let definition = s.definition(&uri, at(&text, "compute();")).unwrap();

    assert_eq!(definition.len(), 1);
    assert_eq!(definition[0].range.start.line, 1);

    s.set_trusted(true);
    let answer = hover_at(&s, &uri, &text, "ANSWER + 1");

    assert!(answer.contains("ANSWER : s64 : 42"), "{answer}");
}

#[test]
fn untrusted_computed_insert_reports_no_unknown_names() {
    let src = "#import \"Basic\";\n\
        CODE :: #run -> string { return \"GENERATED :: 7;\"; };\n\
        #insert CODE;\n\
        main :: () {\n    g := GENERATED;\n    print(\"%\\n\", g);\n}\n";
    let dir = project("insert", &[("main.jai", src)]);
    let (mut server, main) = open_in(&dir, "main.jai");

    assert_eq!(checks(&mut server, &main), Vec::<String>::new(), "{src}");
    server.set_trusted(false);
    assert_eq!(checks(&mut server, &main), Vec::<String>::new(), "{src}");
}

/// A struct whose alignment is computed by a `#run` has no known layout while compile-time
/// code is refused, so a local made from a call returning it has no known type. A call that
/// takes that local, with a procedure of that name in each of two modules, says nothing about
/// which one it means.
#[test]
fn untrusted_call_on_a_value_of_unknown_type_is_not_ambiguous() {
    let main = "#import \"Basic\";\n\
        #import,dir \"first\";\n#import,dir \"second\";\n#import,dir \"third\";\n\
        main :: () {\n    made := make();\n    release(*made);\n}\n";
    let first = "release :: (n: *s64) {}\n";
    let second = "release :: (m: *u8) {}\n";
    let third = "alignment :: () -> s64 { return 16; }\n\
        Aligned :: struct { x: s64 #align #run alignment(); }\n\
        make :: () -> Aligned { a: Aligned; return a; }\n\
        release :: (a: *Aligned) {}\n";
    let dir = project(
        "unknown_argument",
        &[
            ("main.jai", main),
            ("first/module.jai", first),
            ("second/module.jai", second),
            ("third/module.jai", third),
        ],
    );
    let (mut server, doc) = open_in(&dir, "main.jai");

    assert_eq!(checks(&mut server, &doc), Vec::<String>::new());
    server.set_trusted(false);
    server.hover(&doc, "made :=").check(&[Has("made: ?")]);
    assert_eq!(checks(&mut server, &doc), Vec::<String>::new());
}

const SETUP: &str = "    w := compiler_create_workspace(\"app\");\n    \
    options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
    set_build_options(options, w);\n    add_build_file(\"main.jai\", w);\n    \
    add_build_string(\"extra_value :: 41;\", w);\n";

const BUILD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n\
    set_build_options_dc(.{do_output = false});\n{SETUP}}\n";

#[test]
fn untrusted_build_metaprogram_does_not_run_and_the_files_it_names_still_check() {
    let main = "#import \"Basic\";\nmain :: () {\n    count := 1 + 2;\n    print(\"%\\n\", count);\n    bad: s64 = \"text\";\n}\n";
    let uses_built = "#import \"Basic\";\nmain :: () {\n    answer := extra_value + 1;\n    print(\"%\\n\", answer);\n}\n";
    let build = BUILD.replace("{SETUP}", SETUP);
    let dir = project("meta", &[("first.jai", &build), ("main.jai", main)]);
    let (mut server, doc) = open_in(&dir, "main.jai");

    server.set_trusted(false);
    // The program the metaprogram would build is not built, yet the file has its parse and
    // type errors, hover and definitions.
    let errors = checks(&mut server, &doc);

    assert_eq!(errors.len(), 1, "{errors:?}\n{main}");
    server.hover(&doc, "count :=").check(&[Has("count: s64")]);
    let build_doc = server.open("first.jai", &build);

    assert_eq!(checks(&mut server, &build_doc), Vec::<String>::new());

    // A name only the metaprogram defines is unknown without it, and defined with it.
    let dir = project(
        "meta-built",
        &[("first.jai", &build), ("main.jai", uses_built)],
    );
    let (mut server, doc) = open_in(&dir, "main.jai");

    assert_eq!(checks(&mut server, &doc), Vec::<String>::new());
    server.set_trusted(false);
    let errors = checks(&mut server, &doc);

    assert!(
        errors.iter().any(|e| e.contains("extra_value")),
        "{errors:?}"
    );
    assert!(
        errors.iter().all(|e| e.starts_with("unknown identifier")),
        "{errors:?}"
    );
    server.set_trusted(true);
    assert_eq!(checks(&mut server, &doc), Vec::<String>::new());
}

fn send(session: &mut JsonSession, message: Value) -> Vec<Value> {
    session
        .handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn hover_json(session: &mut JsonSession, uri: &str, at: Position, id: u64) -> String {
    let out = send(
        session,
        json!({
            "jsonrpc": "2.0", "id": id, "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": uri },
                "position": { "line": at.line, "character": at.character },
            },
        }),
    );

    out[0]["result"]["contents"]["value"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn protocol_starts_untrusted_and_switches_at_runtime() {
    let dir = project("protocol", &[("main.jai", RUNS)]);
    let uri = uri_of(&dir.join("main.jai")).as_str().to_string();
    let at = at(RUNS, "ANSWER + 1");

    for switch in ["jai/setTrusted", "workspace/didChangeConfiguration"] {
        let mut s = JsonSession::new(Limits::default(), environment());

        send(
            &mut s,
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {
                    "rootUri": uri_of(&dir).as_str(),
                    "initializationOptions": { "trusted": false },
                },
            }),
        );
        send(
            &mut s,
            json!({
                "jsonrpc": "2.0", "method": "textDocument/didOpen",
                "params": { "textDocument": {
                    "uri": uri, "languageId": "jai", "version": 1, "text": RUNS,
                } },
            }),
        );
        assert!(!hover_json(&mut s, &uri, at, 2).contains(": 42"));
        let params = if switch == "jai/setTrusted" {
            json!({ "trusted": true })
        } else {
            json!({ "settings": { "jai": { "trusted": true } } })
        };
        let out = send(
            &mut s,
            json!({ "jsonrpc": "2.0", "method": switch, "params": params }),
        );

        // Diagnostics are published again for the open document.
        assert!(
            out.iter()
                .any(|m| m["method"] == "textDocument/publishDiagnostics"),
            "{switch}: {out:?}"
        );
        assert!(hover_json(&mut s, &uri, at, 3).contains(": 42"), "{switch}");
    }
}

#[test]
fn command_line_flag_is_documented() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_jailsp"))
        .arg("--help")
        .output()
        .unwrap();

    assert!(String::from_utf8_lossy(&out.stdout).contains("--untrusted"));
}

/// A metaprogram that adds a module folder by a literal and one by a computed name.
const FOLDERS: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    w := compiler_create_workspace(\"app\");\n    \
    options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
    array_add(*options.import_path, \"literal\");\n    \
    array_add(*options.import_path, tprint(\"%1%2\", \"comp\", \"uted\"));\n    \
    set_build_options(options, w);\n    add_build_file(\"main.jai\", w);\n}\n";

fn import_errors(dir_name: &str, trusted: bool) -> Vec<String> {
    let main = "#import \"Basic\";\n#import \"Literal\";\n#import \"Computed\";\n\
        main :: () {\n    print(\"%\\n\", literal_value + computed_value);\n}\n";
    let dir = project(
        dir_name,
        &[
            ("first.jai", FOLDERS),
            ("main.jai", main),
            ("literal/Literal.jai", "literal_value :: 1;\n"),
            ("computed/Computed.jai", "computed_value :: 2;\n"),
        ],
    );
    let (mut server, doc) = open_in(&dir, "main.jai");

    server.set_trusted(trusted);
    server
        .pull_diagnostics(&doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_trusted_workspace_takes_the_module_folders_the_metaprogram_recorded() {
    // The run recorded both folders, the computed one too.
    assert_eq!(import_errors("folders-trusted", true), Vec::<String>::new());
}

#[test]
fn an_untrusted_workspace_reads_the_module_folders_from_the_metaprogram_text() {
    // Nothing ran: the literal folder is read from the text, the computed one is not.
    let errors = import_errors("folders-untrusted", false);

    assert!(errors.iter().any(|e| e.contains("Computed")), "{errors:?}");
    assert!(!errors.iter().any(|e| e.contains("Literal")), "{errors:?}");
}

/// A struct holding a `Vec2` from the shipped Linear module, and a local made from it.
const LINEAR_FIELD: &str = "#import \"Extensions/Linear\";\n\
    Holder :: struct {\n    position: Vec2;\n    id: s64;\n}\n\
    make :: () -> Holder {\n    return .{};\n}\n\
    main :: () {\n    held := make();\n    held;\n}\n";

#[test]
fn untrusted_workspace_lays_out_the_shipped_stdlib_types() {
    let dir = project("linear-layout", &[("main.jai", LINEAR_FIELD)]);
    let (mut server, doc) = open_in(&dir, "main.jai");

    server.set_trusted(false);
    // The alignment of a `Vec2` comes from a `#run` in the shipped module, which is not the
    // workspace's code: it runs, so the local keeps its type.
    server
        .hover(&doc, "held;")
        .check(&[Has("Holder"), Lacks("?")]);
}

#[test]
fn untrusted_workspace_does_not_run_its_own_code_through_the_stdlib() {
    let src = "#import \"Basic\";\n\
        mark :: () -> s64 {\n    print(\"ran\\n\");\n    return 8;\n}\n\
        apply :: ($F: () -> s64) -> s64 { return F(); }\n\
        ANSWER :: #run apply(mark);\n\
        main :: () {\n    local := ANSWER;\n    local;\n}\n";
    let dir = project("trust-callback", &[("main.jai", src)]);
    let (mut server, doc) = open_in(&dir, "main.jai");

    server.set_trusted(false);
    // Workspace code did not run.
    server.hover(&doc, "local;").check(&[Lacks(": 8")]);
}

/// A `#run` in a library file that calls a procedure of the workspace, passed to it as a
/// polymorphic parameter, for the length of an array. The workspace's own code holds no
/// `#run`, so only the check on what a running thunk reaches refuses it. The errors of a
/// program that reads the length wrongly: one when the length is known, none when it is not.
fn library_run_reaches(trusted: bool) -> Vec<String> {
    let stdlib = project(
        "trust-library",
        &[(
            "Probe/module.jai",
            "Sized :: struct($F: () -> s64) {\n    data: [#run F()] u8;\n}\n",
        )],
    );
    let work = project(
        "trust-library-work",
        &[(
            "main.jai",
            "#import \"Probe\";\n\
             mark :: () -> s64 {\n    return 8;\n}\n\
             main :: () {\n    v: Sized(mark);\n    wrong: [3] u8 = v.data;\n}\n",
        )],
    );
    let root = stdlib.path().to_path_buf();
    let mut environment = test_support::lsp::lean_environment();

    environment.options = std::sync::Arc::new(move |_| {
        let mut options = jaic::sema::Options::host();

        options.runtime_support = false;
        options.stack_trace = false;
        options.import_paths = vec![root.clone()];
        options.preload_stdlib = Some(root.clone());
        options
    });
    let mut server = start(Setup::environment(environment), work.path());
    let doc = server.open_disk("main.jai");

    server.set_trusted(trusted);
    checks(&mut server, &doc)
}

#[test]
fn untrusted_library_code_does_not_reach_a_workspace_procedure() {
    let trusted = library_run_reaches(true);

    assert_eq!(trusted.len(), 1, "{trusted:?}");
    assert_eq!(library_run_reaches(false), Vec::<String>::new());
}
