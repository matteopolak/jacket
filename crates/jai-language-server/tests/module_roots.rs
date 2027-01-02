//! A module file opened on its own is checked as the module a program imports, not as the
//! program: `#module_parameters` only exist there.
use serde_json::json;
use test_support::lsp::server::Setup;

const PARAMS: &str = "#module_parameters(WIDTH := 16);\n#load \"part.jai\";\nwidth :: WIDTH;\n";
const PART: &str = "twice :: () -> s64 { return WIDTH * 2; }\n";

fn setup() -> Setup {
    Setup::virtual_modules(&[
        ("modules/Extensions/SIMD/module.jai", PARAMS),
        ("modules/Extensions/SIMD/part.jai", PART),
        (
            "modules/Flat.jai",
            "#module_parameters(N := 1);\nflat :: N;\n",
        ),
        ("modules/Plain/module.jai", "plain :: 1;\n"),
    ])
}

/// The errors of `path` opened with `text`.
fn errors(path: &str, text: &str) -> Vec<String> {
    let mut server = setup().start();
    let doc = server.open(path, text);

    server
        .diagnostics(&doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect()
}

#[test]
fn nested_module_with_parameters_has_no_program_error() {
    let e = errors("modules/Extensions/SIMD/module.jai", PARAMS);

    assert!(e.is_empty(), "{PARAMS}\n{e:?}");
}

#[test]
fn file_a_module_loads_is_checked_through_the_module() {
    let e = errors("modules/Extensions/SIMD/part.jai", PART);

    assert!(e.is_empty(), "{PART}\n{e:?}");
}

#[test]
fn flat_module_file_with_parameters() {
    let text = "#module_parameters(N := 1);\nflat :: N;\n";
    let e = errors("modules/Flat.jai", text);

    assert!(e.is_empty(), "{text}\n{e:?}");
}

#[test]
fn module_errors_still_map_to_the_real_file() {
    let text = "#module_parameters(WIDTH := 16);\nbad :: nope;\n";
    let e = errors("modules/Extensions/SIMD/module.jai", text);

    assert!(e.iter().any(|m| m.contains("nope")), "{text}\n{e:?}");
    assert!(
        !e.iter().any(|m| m.contains("module_parameters")),
        "{text}\n{e:?}"
    );
}

#[test]
fn program_files_are_unaffected() {
    let text = "main :: () { x := 1; }\n";
    let e = errors("main.jai", text);

    assert!(e.is_empty(), "{text}\n{e:?}");
}

/// The stub that imports a module root is the server's own: the workspace's diagnostics do not
/// report on it.
#[test]
fn the_import_stub_of_a_module_is_not_a_workspace_file() {
    let text = "#module_parameters(N := 1);\nflat :: N;\n";
    let mut server = setup()
        .capabilities(json!({ "textDocument": { "diagnostic": {} } }))
        .start();
    let doc = server.open("modules/Flat.jai", text);
    let e: Vec<String> = server
        .pull_diagnostics(&doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect();

    assert!(e.is_empty(), "{text}\n{e:?}");

    server.settle();

    let reported = server.workspace_diagnostics();
    let stub = server.uri("modules/.jacket-module-root.jai");

    assert!(reported.contains(&doc.uri().to_owned()), "{reported:?}");
    assert!(!reported.contains(&stub), "{reported:?}");
}
