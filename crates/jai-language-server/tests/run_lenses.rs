//! "Run" and "Debug" lenses over the `main` that is a program's entry.
use serde_json::json;
use test_support::lsp::{at, open_file, project, uri_of};

const MAIN: &str = "#import \"Basic\";\nmain :: () {\n    print(\"hi\\n\");\n}\n";

const BUILD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    set_build_options_dc(.{do_output = false});\n    w := compiler_create_workspace(\"app\");\n    \
    add_build_file(\"src/app.jai\", w);\n}\n";

/// The lenses of `file` in a project of `files`: (title, command, argument) of each.
fn lenses(
    name: &str,
    files: &[(&str, &str)],
    file: &str,
) -> (std::path::PathBuf, Vec<(String, String, serde_json::Value)>) {
    let dir = project(name, files);
    let (s, uri, text) = open_file(dir.path(), file);
    let found = s
        .code_lenses(&uri)
        .unwrap()
        .into_iter()
        .filter(|lens| lens.command.command.ends_with("Program"))
        .inspect(|lens| assert_eq!(lens.range.start, at(&text, "main ::"), "over the name"))
        .map(|lens| {
            (
                lens.command.title,
                lens.command.command,
                lens.command.arguments[0].clone(),
            )
        })
        .collect();

    (dir.path().to_path_buf(), found)
}

#[test]
fn a_program_with_nothing_around_it_runs_by_itself() {
    let (dir, found) = lenses("run-lens-alone", &[("tool.jai", MAIN)], "tool.jai");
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
    assert_eq!(
        argument["file"],
        json!(uri_of(&dir.join("tool.jai")).path())
    );
    assert_eq!(argument["target"], argument["file"]);
}

#[test]
fn an_entry_of_jacket_toml_is_built_through_the_project() {
    let files = [
        ("jacket.toml", "[project]\nentry = \"app.jai\"\n"),
        ("app.jai", MAIN),
    ];
    let (_, found) = lenses("run-lens-project", &files, "app.jai");

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].2["via"], "project");
}

#[test]
fn a_file_a_build_script_adds_runs_through_the_script() {
    let files = [("build.jai", BUILD), ("src/app.jai", MAIN)];
    let (dir, found) = lenses("run-lens-script", &files, "src/app.jai");

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].2["via"], "script");
    assert_eq!(
        found[0].2["target"],
        json!(uri_of(&dir.join("build.jai")).path())
    );
    assert_eq!(
        found[0].2["file"],
        json!(uri_of(&dir.join("src/app.jai")).path())
    );
}

#[test]
fn a_main_in_a_file_another_file_loads_has_no_lens() {
    let files = [
        ("main.jai", "#load \"util.jai\";\nmain :: () {}\n"),
        ("util.jai", "main :: () {}\n"),
    ];

    assert!(lenses("run-lens-loaded", &files, "util.jai").1.is_empty());
    assert_eq!(lenses("run-lens-loader", &files, "main.jai").1.len(), 2);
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
        assert!(
            lenses("run-lens-module", &files, file).1.is_empty(),
            "{file}"
        );
    }
}

#[test]
fn only_a_procedure_main_at_the_top_level_has_a_lens() {
    let files = [
        ("a.jai", "outer :: () {\n    main :: () {}\n}\n"),
        ("b.jai", "main := 3;\n"),
    ];

    assert!(lenses("run-lens-nested", &files, "a.jai").1.is_empty());
    assert!(lenses("run-lens-variable", &files, "b.jai").1.is_empty());
}

#[test]
fn the_setting_turns_them_off() {
    let dir = project("run-lens-setting", &[("tool.jai", MAIN)]);
    let (mut s, uri, _) = open_file(dir.path(), "tool.jai");
    let count = |s: &jai_language_server::Session| {
        s.code_lenses(&uri)
            .unwrap()
            .iter()
            .filter(|lens| lens.command.command.ends_with("Program"))
            .count()
    };

    assert_eq!(count(&s), 2);
    s.set_run_lenses(false);
    assert_eq!(count(&s), 0);
}
