//! Project discovery follows what a build metaprogram did when it ran, not a scan of its
//! text: computed paths, files added in a loop, and import paths built with `tprint` or kept
//! in a variable are all found, and a metaprogram that fails later leaves the last good facts.
use serde_json::json;
use test_support::TempDir;
use test_support::lsp::server::{Doc, Expect::*, Server, Setup};

fn codes(server: &mut Server, doc: &Doc) -> Vec<String> {
    let found = server.pull_diagnostics(doc);

    found.into_iter().map(|d| d.code).collect()
}

fn check_errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .pull_diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect()
}

/// A server whose workspace holds `files`.
fn workspace(files: &[(&str, &str)]) -> Server {
    Setup::stdlib()
        .capabilities(json!({ "textDocument": { "diagnostic": {} } }))
        .project(files)
        .start()
}

const NO_ERRORS: [&str; 0] = [];

const NOT_IN_PROGRAM: &str = "not-in-program";

const HEAD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    set_build_options_dc(.{do_output = false});\n    w := compiler_create_workspace(\"app\");\n    \
    options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n";

const TAIL: &str = "    set_build_options(options, w);\n{ADD}}\n";

fn build_with(options: &str, add: &str) -> String {
    format!("{HEAD}{options}{}", TAIL.replace("{ADD}", add))
}

const TOML: &str = "[project]\nentry = [\"build.jai\"]\n";

const MAIN: &str = "#import \"Basic\";\nhelper :: (x: int) -> int { return x * 2; }\n\
    main :: () {\n    answer := helper(21);\n    print(\"%\\n\", answer);\n}\n";

/// `main.jai` is checked, hovered and navigated as part of the program the build file builds.
fn works(server: &mut Server, main: &Doc, what: &str) {
    assert_eq!(check_errors(server, main), NO_ERRORS, "{what}");
    server.hover(main, "answer :=").check(&[Has("answer: s64")]);

    let def = server.definition(main, "helper(21)");

    assert!(
        def.iter().any(|l| l.uri.ends_with("main.jai")),
        "{what}: {def:?}"
    );
}

/// `build.jai` adding `add` to the build of `src/main.jai`, which holds `main`, beside `extra`
/// files; `main.jai` is open.
fn built(add: &str, main: &str, extra: &[(&str, &str)]) -> (Server, Doc) {
    let build = build_with("", add);
    let mut files = vec![
        ("jacket.toml", TOML),
        ("build.jai", build.as_str()),
        ("src/main.jai", main),
    ];

    files.extend_from_slice(extra);
    let mut server = workspace(&files);
    let doc = server.open_disk("src/main.jai");

    (server, doc)
}

#[test]
fn path_built_with_tprint_and_filepath() {
    let (mut server, main) = built(
        "    add_build_file(tprint(\"%/src/main.jai\", #filepath), w);\n",
        MAIN,
        &[],
    );

    works(&mut server, &main, "tprint");
}

#[test]
fn path_kept_in_a_variable() {
    let (mut server, main) = built(
        "    entry := \"src\";\n    full := tprint(\"%/main.jai\", entry);\n    add_build_file(full, w);\n",
        MAIN,
        &[],
    );

    works(&mut server, &main, "variable");
}

#[test]
fn files_added_in_a_loop() {
    let text = MAIN.replace(
        "answer := helper(21);",
        "answer := helper(21) + extra_value;",
    );
    let (mut server, main) = built(
        "    names := string.[\"main\", \"extra\"];\n    for names add_build_file(tprint(\"src/%.jai\", it), w);\n",
        &text,
        &[("src/extra.jai", "extra_value :: 1;\n")],
    );

    works(&mut server, &main, "loop");
    // The other added file belongs to the same program.
    let extra = server.open_disk("src/extra.jai");

    assert_eq!(check_errors(&mut server, &extra), NO_ERRORS);
    server
        .hover(&extra, "extra_value")
        .check(&[Has("extra_value")]);
}

const TOOLS_MAIN: &str = "#import \"Basic\";\n#import \"Tools\";\nmain :: () {\n    \
    answer := tool_value + 1;\n    print(\"%\\n\", answer);\n}\n";

fn import_path_options(extra: &str) -> String {
    format!(
        "{extra}    dirs: [..] string;\n    array_add(*dirs, ..options.import_path);\n    \
         array_add(*dirs, vendor);\n    options.import_path = dirs;\n"
    )
}

fn import_path_project(vendor: &str) -> (Server, String) {
    let options = import_path_options(vendor);
    let build = build_with(
        &options,
        "    add_build_file(tprint(\"%/src/main.jai\", #filepath), w);\n",
    );
    let server = workspace(&[
        ("jacket.toml", TOML),
        ("build.jai", &build),
        ("vendor/Tools.jai", "tool_value :: 41;\n"),
        ("src/main.jai", TOOLS_MAIN),
    ]);

    (server, build)
}

/// Goto on the module string finds the file in the computed folder.
fn finds_tools(server: &mut Server, main: &Doc) {
    let found = server.definition(main, "\"T|ools\"");

    assert!(
        found.len() == 1 && found[0].uri.ends_with("/vendor/Tools.jai"),
        "{found:?}"
    );
}

#[test]
fn import_path_added_with_tprint_resolves_imports() {
    let (mut server, _) = import_path_project("    vendor := tprint(\"%vendor\", #filepath);\n");
    let main = server.open_disk("src/main.jai");

    assert_eq!(check_errors(&mut server, &main), NO_ERRORS);
    server
        .hover(&main, "answer :=")
        .check(&[Has("answer: s64")]);
    finds_tools(&mut server, &main);
    // So does completion of module names.
    server
        .completion(&main, "\"T|ools\"")
        .check(&["Tools"], &[]);
}

#[test]
fn import_path_kept_in_a_variable_resolves_imports() {
    let (mut server, _) = import_path_project(
        "    base := #filepath;\n    folder := \"vendor\";\n    vendor := tprint(\"%%\", base, folder);\n",
    );
    let main = server.open_disk("src/main.jai");

    assert_eq!(check_errors(&mut server, &main), NO_ERRORS);
    finds_tools(&mut server, &main);
}

#[test]
fn a_metaprogram_that_fails_later_keeps_the_last_good_facts() {
    let (mut server, build) =
        import_path_project("    vendor := tprint(\"%vendor\", #filepath);\n");
    let main = server.open_disk("src/main.jai");

    assert_eq!(check_errors(&mut server, &main), NO_ERRORS);
    // The build file now fails before it does anything (a file that does not exist).
    let broken = build.replace(
        "add_build_file(tprint(\"%/src/main.jai\", #filepath), w);",
        "add_build_file(\"src/missing.jai\", w);",
    );

    server.open("build.jai", &broken);
    // The folder the last good run added is still searched for module names.
    server
        .completion(&main, "\"T|ools\"")
        .check(&["Tools"], &[]);
    finds_tools(&mut server, &main);
}

/// Running the metaprogram must not touch the disk: its writes stay in the sandbox.
#[test]
fn the_run_cannot_write_files() {
    let leak = TempDir::new("jailsp-facts-sandbox");
    let target = leak.join("leaked.txt");
    let write = format!(
        "    write_entire_file(\"{}\", \"leak\");\n",
        target.display()
    );
    let build = build_with(
        "",
        &format!("{write}    add_build_file(tprint(\"%/src/main.jai\", #filepath), w);\n"),
    )
    .replace(
        "#import \"Compiler\";",
        "#import \"Compiler\";\n#import \"File\";",
    );
    let mut server = workspace(&[
        ("jacket.toml", TOML),
        ("build.jai", &build),
        ("src/main.jai", MAIN),
    ]);
    let main = server.open_disk("src/main.jai");

    works(&mut server, &main, "sandbox");
    assert!(!target.exists(), "the metaprogram wrote {target:?}");
}

fn built_project() -> Server {
    let build = build_with(
        "",
        "    add_build_file(tprint(\"%/src/main.jai\", #filepath), w);\n",
    );

    workspace(&[
        ("jacket.toml", TOML),
        ("build.jai", &build),
        ("src/main.jai", MAIN),
        ("src/loose.jai", "loose :: () {}\n"),
    ])
}

/// Asking whether a file is reached before the metaprogram has run does not note a file the
/// build adds, and leaves the facts that run records to be used afterwards.
#[test]
fn a_file_the_build_adds_is_not_noted_by_the_first_pull() {
    let mut server = built_project();
    let main = server.open_disk("src/main.jai");
    let first = codes(&mut server, &main);

    assert!(!first.iter().any(|c| c == NOT_IN_PROGRAM), "{first:?}");
    works(&mut server, &main, "after the first pull");
}

/// A file the build does not add is noted once the run is known, and is noted again when an
/// edit to a file of the build graph is reverted.
#[test]
fn the_note_returns_when_an_edit_to_the_build_graph_is_reverted() {
    let mut server = built_project();
    let mut main = server.open_disk("src/main.jai");
    let loose = server.open_disk("src/loose.jai");
    let first = codes(&mut server, &main);

    assert!(!first.iter().any(|c| c == NOT_IN_PROGRAM), "{first:?}");
    let first = codes(&mut server, &loose);

    assert!(first.iter().any(|c| c == NOT_IN_PROGRAM), "{first:?}");
    let text = main.text().to_owned();

    server.replace(&mut main, &format!("{text}\n// edited\n"));
    codes(&mut server, &loose);
    server.replace(&mut main, &text);

    let reverted = codes(&mut server, &loose);

    assert!(reverted.iter().any(|c| c == NOT_IN_PROGRAM), "{reverted:?}");
}

const TARGETED: &str = "#import \"Basic\";\n#if OS == .LINUX {\n    on_linux :: () -> int { return 1; }\n} else {\n    \
    on_other :: () -> int { return 2; }\n}\nmain :: () {}\n";

/// The build that sets `options` checks the branch of `TARGETED` that declares `name`.
fn checks_branch(options: &str, name: &str) {
    let build = build_with(
        options,
        "    add_build_file(tprint(\"%/src/main.jai\", #filepath), w);\n",
    );
    let mut server = workspace(&[
        ("jacket.toml", TOML),
        ("build.jai", &build),
        ("src/main.jai", TARGETED),
    ]);
    let main = server.open_disk("src/main.jai");

    server
        .hover(&main, name)
        .check(&[Has("-> int"), Lacks("Source syntax declaration")]);
}

/// The target the build sets for its workspace is the one the program is checked for, whatever
/// the editor's own is.
#[test]
fn the_target_the_build_sets_decides_which_branch_is_checked() {
    checks_branch(
        "    options.os_target = .LINUX;\n    options.cpu_target = .X64;\n",
        "on_linux ::",
    );
    checks_branch(
        "    options.os_target = .WINDOWS;\n    options.cpu_target = .X64;\n",
        "on_other ::",
    );
}

/// Code that holds only for the target the build sets is not an error in the editor.
#[test]
fn an_assert_on_the_targets_os_holds_for_the_build_set_target() {
    let build = build_with(
        "    options.os_target = .LINUX;\n    options.cpu_target = .X64;\n",
        "    add_build_file(tprint(\"%/src/main.jai\", #filepath), w);\n",
    );
    let mut server = workspace(&[
        ("jacket.toml", TOML),
        ("build.jai", &build),
        (
            "src/main.jai",
            "#import \"Basic\";\n#assert OS == .LINUX;\nmain :: () {}\n",
        ),
    ]);
    let main = server.open_disk("src/main.jai");

    assert_eq!(check_errors(&mut server, &main), NO_ERRORS);
}

/// A file that a `#load` with a computed path brings in is part of the program.
#[test]
fn a_file_a_computed_load_brings_in_is_not_noted() {
    let mut server = workspace(&[
        ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
        (
            "main.jai",
            "#import \"Basic\";\n#insert #run tprint(\"#load \\\"%1%2\\\";\", \"li\", \"b.jai\");\nmain :: () { helper(); }\n",
        ),
        ("lib.jai", "helper :: () {}\n"),
    ]);
    let main = server.open_disk("main.jai");
    let lib = server.open_disk("lib.jai");

    assert_eq!(check_errors(&mut server, &main), NO_ERRORS);
    let found = codes(&mut server, &lib);

    assert!(!found.iter().any(|c| c == NOT_IN_PROGRAM), "{found:?}");
}
