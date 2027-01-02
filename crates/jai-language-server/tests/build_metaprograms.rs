//! Files a build metaprogram (`first.jai`) compiles with `compiler_create_workspace` are
//! checked and answered like any others, with or without a message loop.
use jai_language_server::{DocumentUri, Session};
use test_support::TempDir;
use test_support::lsp::server::{Doc, Expect::Has, Server, Setup};
use test_support::lsp::{open_file, position, project, uri_of};

/// Only for the test that counts compiles.
fn hover_at(s: &Session, uri: &DocumentUri, text: &str, marker: &str) -> String {
    let byte = text.find(marker).unwrap();

    s.hover(uri, position(text, byte))
        .unwrap()
        .expect("hover")
        .contents
        .value
}

/// A server on `folder` with `file` of it open.
fn opened(folder: &TempDir, file: &str) -> (Server, Doc) {
    Setup::stdlib().workspace_at(folder.path()).open_disk(file)
}

/// The messages of the type errors published for `doc`.
fn check_errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect()
}

const SETUP: &str = "    w := compiler_create_workspace(\"app\");\n    \
                     options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
                     set_build_options(options, w);\n    add_build_file(\"main.jai\", w);\n    \
                     add_build_string(\"extra_value :: 41;\", w);\n";

const MAIN: &str = "#import \"Basic\";\nmain :: () {\n    answer := extra_value + 1;\n    \
                    print(\"%\\n\", answer);\n}\n";

const WITH_LOOP: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n\
    set_build_options_dc(.{do_output = false});\n{SETUP}    compiler_begin_intercept(w);\n    \
    while true {\n        message := compiler_wait_for_message();\n        \
    if message.kind == .COMPLETE break;\n    }\n    compiler_end_intercept(w);\n}\n";

const WITHOUT_LOOP: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n\
    set_build_options_dc(.{do_output = false});\n{SETUP}}\n";

fn metaprogram(template: &str) -> String {
    template.replace("{SETUP}", SETUP)
}

fn assert_real_hover(name: &str, meta: &str) {
    let dir = project(name, &[("first.jai", meta), ("main.jai", MAIN)]);
    let (mut server, main) = opened(&dir, "main.jai");

    server
        .hover(&main, "answer :=")
        .check(&[Has("answer: s64")]);
    assert_eq!(
        check_errors(&mut server, &main),
        Vec::<String>::new(),
        "{meta}"
    );
}

#[test]
fn file_built_with_an_intercept_loop_gets_a_checked_hover() {
    assert_real_hover("loop", &metaprogram(WITH_LOOP));
}

#[test]
fn file_built_without_a_message_loop_gets_a_checked_hover() {
    assert_real_hover("noloop", &metaprogram(WITHOUT_LOOP));
}

#[test]
fn built_file_without_main_reports_no_missing_entry() {
    let lib = "#import \"Basic\";\nhelper :: () -> int {\n    value := extra_value * 2;\n    return value;\n}\n";

    for (name, template) in [("nomain-loop", WITH_LOOP), ("nomain-plain", WITHOUT_LOOP)] {
        let dir = project(
            name,
            &[("first.jai", &metaprogram(template)), ("main.jai", lib)],
        );
        let (mut server, main) = opened(&dir, "main.jai");
        let errors = check_errors(&mut server, &main);

        assert!(errors.is_empty(), "{name}: {errors:?}");
        server.hover(&main, "value :=").check(&[Has("value: s64")]);
    }
}

/// Without the metaprogram nothing defines `extra_value`: the tests above pass because the
/// built program was used.
#[test]
fn control_without_the_metaprogram_reports_the_missing_name() {
    let dir = project("control", &[("main.jai", MAIN)]);
    let (mut server, main) = opened(&dir, "main.jai");
    let errors = check_errors(&mut server, &main);

    assert!(
        errors.iter().any(|e| e.contains("extra_value")),
        "{errors:?}"
    );
}

#[test]
fn file_of_a_project_module_is_checked_through_the_program_importing_it() {
    let folder = project(
        "module",
        &[
            (
                "main.jai",
                "#import \"Basic\";\n#import \"Grid\"(SIZE = 3);\nmain :: () { print(\"%\\n\", cells); }\n",
            ),
            (
                "modules/Grid/module.jai",
                "#module_parameters(SIZE: int);\n#load \"cells.jai\";\n",
            ),
            ("modules/Grid/cells.jai", "cells :: SIZE * 2;\n"),
        ],
    );
    let (mut server, cells) = opened(&folder, "modules/Grid/cells.jai");

    server.hover(&cells, "cells ::").check(&[Has("6")]);
    assert_eq!(check_errors(&mut server, &cells), Vec::<String>::new());
}

#[test]
fn stray_files_do_not_push_out_the_projects_compile() {
    let folder = project(
        "stray",
        &[
            (
                "main.jai",
                "#import \"Basic\";\nmain :: () { total := 1; print(\"%\\n\", total); }\n",
            ),
            ("scratch/one.jai", "one :: 1;\n"),
            ("scratch/two.jai", "two :: 2;\n"),
        ],
    );
    let (mut s, main, main_text) = open_file(&folder, "main.jai");
    let mut strays = Vec::new();

    for name in ["scratch/one.jai", "scratch/two.jai"] {
        let path = folder.join(name);
        let text = std::fs::read_to_string(&path).unwrap();

        s.open(uri_of(&path), 1, text.clone()).unwrap();
        strays.push((uri_of(&path), text));
    }

    hover_at(&s, &main, &main_text, "total :=");

    for (uri, text) in &strays {
        hover_at(&s, uri, text, &text[..3]);
    }

    let (compiled, _) = s.compile_counts();

    hover_at(&s, &main, &main_text, "total :=");
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the project's compile was kept"
    );
}

#[test]
fn polymorphs_nothing_calls_keep_their_compile_time_constants_after_the_release() {
    let folder = project(
        "released",
        &[(
            "main.jai",
            "#import \"Basic\";\nhelper :: () -> int { return 5; }\nVALUE :: #run helper();\n\
             later :: (x: $T) -> T {\n    k :: #run helper();\n    scaled := x * k;\n    return scaled;\n}\n\
             main :: () { print(\"%\\n\", VALUE); }\n",
        )],
    );
    let (mut server, main) = opened(&folder, "main.jai");

    server.hover(&main, "VALUE ::").check(&[Has("5")]);
    // `later` is never called: its sketch ran `helper` before the compile released it.
    server.hover(&main, "scaled :=").check(&[Has("scaled")]);
    server.hover(&main, "VALUE ::").check(&[Has("5")]);
}

#[test]
fn constants_built_in_freed_compile_time_memory_still_hover() {
    let folder = project(
        "heap",
        &[(
            "main.jai",
            "#import \"Basic\";\nmake :: () -> string { return copy_string(\"hello\"); }\n\
             NAME :: #run make();\nmain :: () { print(\"%\\n\", NAME); }\n",
        )],
    );
    let (mut server, main) = opened(&folder, "main.jai");

    // The string `make` allocated is freed with the compile; the constant keeps its own copy.
    server.hover(&main, "NAME ::").check(&[Has("hello")]);
    server.hover(&main, "NAME);").check(&[Has("hello")]);
}
