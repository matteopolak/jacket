//! Module folders found without a `jacket.toml`: `modules/` in the folders above the root file up to
//! the workspace folder, `jacket.toml`'s `import-path`, and the paths a build metaprogram adds.
use std::path::Path;

use jai_language_server::SemanticTokenKind;
use serde_json::json;
use test_support::lsp::server::Setup;
use test_support::lsp::{modules_environment, position, project};

/// The repository's stdlib plus a `modules` directory beside the main file.
fn setup() -> Setup {
    Setup::environment(modules_environment(None))
}

#[test]
fn qualified_constants_globals_and_primitive_aliases_keep_declaration_targets() {
    let text = "Values :: #import \"Values\";\nmain :: () { a := Values.answer; b := Values.enabled; word: Values.Word = 0; }\n";
    let dir = project(
        "value-definitions",
        &[
            ("main.jai", text),
            (
                "modules/Values/module.jai",
                "answer :: 7;\nenabled: bool;\nWord :: u64;\n",
            ),
        ],
    );
    let mut server = setup().workspace_at(&dir).start();
    let main = server.open("main.jai", text);

    for (member, line) in [("answer", 0), ("enabled", 1), ("Word", 2)] {
        let cursor = format!("Values.|{member}");
        let found = server.definition(&main, cursor.as_str());

        assert_eq!(found.len(), 1, "{member}: {found:?}\n{text}");
        assert!(
            found[0].uri.ends_with("/modules/Values/module.jai"),
            "{found:?}"
        );
        assert_eq!(found[0].range.start.line, line, "{member}: {found:?}");
    }
}

/// The type-checker errors of `file` when the workspace folder is `folder`.
fn errors(folder: &Path, file: &str) -> Vec<String> {
    errors_trusting(folder, file, true)
}

/// [`errors`] for a workspace that may or may not run its metaprograms.
fn errors_trusting(folder: &Path, file: &str, trusted: bool) -> Vec<String> {
    let mut server = setup()
        .workspace_at(folder)
        .settings(json!({ "trusted": trusted }))
        .start();
    let doc = server.open_disk(file);

    server
        .diagnostics(&doc)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect()
}

const APP: &str =
    "#import \"Basic\";\n#import \"Tools\";\nmain :: () { print(\"%\\n\", tool()); }\n";

const TOOLS: &str = "tool :: () -> int { return 7; }\n";

#[test]
fn modules_folder_of_an_ancestor_is_searched() {
    let dir = project(
        "ancestor",
        &[
            ("modules/Tools/module.jai", TOOLS),
            ("server/app/main.jai", APP),
        ],
    );

    assert_eq!(errors(&dir, "server/app/main.jai"), Vec::<String>::new());
}

#[test]
fn folders_above_the_workspace_are_not_searched() {
    let dir = project(
        "outside",
        &[
            ("modules/Tools/module.jai", TOOLS),
            ("project/main.jai", APP),
        ],
    );
    let found = errors(&dir.join("project"), "main.jai");

    assert!(
        found.iter().any(|e| e.contains("Tools")),
        "an import outside the workspace stays unresolved: {found:?}"
    );
}

#[test]
fn jacket_toml_import_path_is_searched() {
    let dir = project(
        "toml",
        &[
            (
                "jacket.toml",
                "[project]\nimport-path = [\"vendor/mods\"]\n",
            ),
            ("vendor/mods/Tools.jai", TOOLS),
            ("src/main.jai", APP),
        ],
    );

    assert_eq!(errors(&dir, "src/main.jai"), Vec::<String>::new());
}

#[test]
fn import_path_written_in_a_build_metaprogram_is_searched_when_it_is_not_run() {
    let meta = "#run {\n    options := get_build_options();\n    import_path: [..] string;\n    \
                array_add(*import_path, \"third_party\");\n    array_add(*import_path, ..options.import_path);\n    \
                options.import_path = import_path;\n}\n";
    let dir = project(
        "meta",
        &[
            ("first.jai", meta),
            ("third_party/Tools.jai", TOOLS),
            ("src/main.jai", APP),
        ],
    );

    assert_eq!(
        errors_trusting(&dir, "src/main.jai", false),
        Vec::<String>::new()
    );
}

#[test]
fn constant_struct_literals_navigate_and_highlight_like_variables() {
    let module = "StencilFaceState :: struct { compare: CompareFunction; failOp: StencilOperation; }\nCompareFunction :: enum u32 #specified { Never :: 1; Always :: 8; }\nStencilOperation :: enum u32 #specified { Keep :: 1; Zero :: 2; }\n";
    let text = "Wgpu :: #import \"Wgpu_Like\";\nGLOBAL :: Wgpu.StencilFaceState.{\n    compare = Wgpu.CompareFunction.Always,\n    failOp = Wgpu.StencilOperation.Keep,\n};\nmain :: () {\n    LOCAL :: Wgpu.StencilFaceState.{\n        compare = Wgpu.CompareFunction.Always,\n    };\n    variable := Wgpu.StencilFaceState.{\n        compare = Wgpu.CompareFunction.Always,\n    };\n}\n";
    let dir = project(
        "constant-literals",
        &[("main.jai", text), ("modules/Wgpu_Like/module.jai", module)],
    );
    let mut server = setup().workspace_at(&dir).start();
    let main = server.open("main.jai", text);
    let tokens = server.semantic_tokens(&main);

    // Every declaration form, none of them used: the global constant, the local constant and the
    // local variable.
    for n in 0..3 {
        for (name, target, kind) in [
            ("StencilFaceState.{", 0, SemanticTokenKind::Type),
            ("CompareFunction.Always", 1, SemanticTokenKind::Type),
            ("Always,", 1, SemanticTokenKind::EnumMember),
        ] {
            let offset = text.match_indices(name).nth(n).unwrap().0;
            let at = |offset: usize| position(text, offset);
            let position = at(offset);
            // Inside the name, not only on its first character.
            let found = server.definition(&main, at(offset + 3));

            assert_eq!(found.len(), 1, "{name} #{n}: {found:?}\n{text}");
            assert!(
                found[0].uri.ends_with("/modules/Wgpu_Like/module.jai"),
                "{found:?}"
            );
            assert_eq!(found[0].range.start.line, target, "{name} #{n}: {found:?}");
            let token = tokens.iter().find(|t| t.position == position);

            assert_eq!(token.map(|t| t.kind), Some(kind), "{name} #{n}");
        }
    }
}

#[test]
/// With no program importing it, an opened `module.jai` is still checked as a module, so
/// `#module_parameters` and its values are known.
fn an_opened_module_file_is_checked_as_an_imported_module() {
    let module = "#module_parameters(VERBOSE := false);\n#if VERBOSE { LEVEL :: 2; } else { LEVEL :: 1; }\nlevel :: () -> int { return LEVEL; }\n";
    let dir = project("module-entry", &[("modules/Config/module.jai", module)]);

    assert_eq!(
        errors(&dir, "modules/Config/module.jai"),
        Vec::<String>::new()
    );
}

#[test]
fn qualified_module_scope_members_complete_and_navigate_without_becoming_imports() {
    let text = "M :: #import \"Values\";\nmain :: () { x:=M.hidden; }\n";
    let module =
        "#scope_module; hidden :: 42; #scope_file; file_only :: 13; #scope_export; public :: 7;\n";
    let (mut server, main) =
        Setup::virtual_modules(&[("main.jai", text), ("modules/Values/module.jai", module)])
            .open(text);
    let definitions = server.definition(&main, "M.|hidden");

    assert_eq!(definitions.len(), 1, "{text}\n{definitions:?}");
    assert!(
        definitions[0].uri.ends_with("/Values/module.jai"),
        "{definitions:?}"
    );
    server
        .completion(&main, "M.|hidden")
        .check(&["hidden"], &["file_only"]);
    server.completion(&main, "|x:=").check(&[], &["hidden"]);
}
