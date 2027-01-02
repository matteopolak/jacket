//! "Run" and "Debug" lenses over the `main` that is a program's entry.
use jai_language_server::DocumentUri;
use serde_json::{Value, json};
use test_support::lsp::server::{Doc, Server, Setup};

const MAIN: &str = "#import \"Basic\";\nmain :: () {\n    print(\"hi\\n\");\n}\n";

const BUILD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    set_build_options_dc(.{do_output = false});\n    w := compiler_create_workspace(\"app\");\n    \
    add_build_file(\"src/app.jai\", w);\n}\n";

/// A server over a project of `files` with `file` open.
fn opened(files: &[(&str, &str)], file: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().project(files).start();
    let doc = server.open_disk(file);

    (server, doc)
}

/// The run and debug lenses of `doc`: (title, command, argument) of each.
fn run_lenses(server: &mut Server, doc: &Doc) -> Vec<(String, String, Value)> {
    server
        .code_lenses(doc)
        .into_iter()
        .filter(|lens| lens.command.ends_with("Program"))
        .inspect(|lens| {
            assert_eq!(lens.range.start, doc.position("main ::"), "over the name");
        })
        .map(|lens| (lens.title, lens.command, lens.arguments[0].clone()))
        .collect()
}

/// The lenses of `file` in a project of `files`.
fn lenses(files: &[(&str, &str)], file: &str) -> (Server, Vec<(String, String, Value)>) {
    let (mut server, doc) = opened(files, file);
    let found = run_lenses(&mut server, &doc);

    (server, found)
}

/// The path of `name` as a lens names it.
fn path_of(server: &Server, name: &str) -> Value {
    json!(DocumentUri::parse(&server.uri(name)).unwrap().path())
}

#[test]
fn a_program_with_nothing_around_it_runs_by_itself() {
    let (server, found) = lenses(&[("tool.jai", MAIN)], "tool.jai");
    let titles: Vec<_> = found
        .iter()
        .map(|(t, c, _)| (t.as_str(), c.as_str()))
        .collect();

    assert_eq!(
        titles,
        [("▶ Run", "jai.runProgram"), ("Debug", "jai.debugProgram")]
    );
    let argument = &found[0].2;

    assert_eq!(argument["via"], "file");
    assert_eq!(argument["file"], path_of(&server, "tool.jai"));
    assert_eq!(argument["target"], argument["file"]);
}

#[test]
fn an_entry_of_jacket_toml_is_built_through_the_project() {
    let files = [
        ("jacket.toml", "[project]\nentry = \"app.jai\"\n"),
        ("app.jai", MAIN),
    ];
    let (_, found) = lenses(&files, "app.jai");

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].2["via"], "project");
}

#[test]
fn a_file_a_build_script_adds_runs_through_the_script() {
    let files = [("build.jai", BUILD), ("src/app.jai", MAIN)];
    let (server, found) = lenses(&files, "src/app.jai");

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].2["via"], "script");
    assert_eq!(found[0].2["target"], path_of(&server, "build.jai"));
    assert_eq!(found[0].2["file"], path_of(&server, "src/app.jai"));
}

#[test]
fn a_main_in_a_file_another_file_loads_has_no_lens() {
    let files = [
        ("main.jai", "#load \"util.jai\";\nmain :: () {}\n"),
        ("util.jai", "main :: () {}\n"),
    ];

    assert!(lenses(&files, "util.jai").1.is_empty());
    assert_eq!(lenses(&files, "main.jai").1.len(), 2);
}

#[test]
fn a_main_in_a_module_has_no_lens() {
    let files = [
        ("main.jai", "#import \"Tool\";\nmain :: () {}\n"),
        (
            "modules/Tool/module.jai",
            "#load \"part.jai\";\nmain :: () {}\n",
        ),
        ("modules/Tool/part.jai", "main :: () {}\n"),
    ];

    for file in ["modules/Tool/module.jai", "modules/Tool/part.jai"] {
        assert!(lenses(&files, file).1.is_empty(), "{file}");
    }
}

#[test]
fn only_a_procedure_main_at_the_top_level_has_a_lens() {
    let files = [
        ("a.jai", "outer :: () {\n    main :: () {}\n}\n"),
        ("b.jai", "main := 3;\n"),
    ];

    assert!(lenses(&files, "a.jai").1.is_empty());
    assert!(lenses(&files, "b.jai").1.is_empty());
}

#[test]
fn the_setting_turns_them_off() {
    let (mut server, tool) = opened(&[("tool.jai", MAIN)], "tool.jai");

    assert_eq!(run_lenses(&mut server, &tool).len(), 2);
    server.configure(json!({ "codeLens": { "run": false } }));
    assert_eq!(run_lenses(&mut server, &tool).len(), 0);
}
