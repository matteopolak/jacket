//! Ours: a file of a module no entry sits beside is answered in the program that imports the
//! module, and one no program reaches still knows the builtin types and its own module.
use jai_language_server::{DiagnosticCode, SemanticTokenKind, Session};
use test_support::lsp::{at, open_file, project};

const SHAPES: &str = "#load \"types.jai\";\n#load \"area.jai\";\n";
const TYPES: &str = "Shape :: struct {\n    width: float;\n    solid: bool;\n}\n";
const AREA: &str = "area :: (shape: Shape) -> float {\n    return shape.width;\n}\n";

fn check_area(s: &Session, uri: &jai_language_server::DocumentUri, text: &str) {
    let unknown: Vec<_> = s
        .diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect();

    assert_eq!(unknown, Vec::<String>::new());

    for name in ["Shape)", "float {"] {
        let hover = s
            .hover(uri, at(text, name))
            .unwrap()
            .unwrap_or_else(|| panic!("no hover on {name}"));

        assert!(!hover.contents.value.is_empty(), "{name}");
    }

    let tokens = s.semantic_tokens(uri).unwrap();

    for name in ["Shape)", "float {"] {
        let want = at(text, name);

        assert!(
            tokens
                .iter()
                .any(|t| t.position == want && t.kind == SemanticTokenKind::Type),
            "no type token on {name}: {tokens:?}"
        );
    }
}

#[test]
fn a_module_file_a_nested_program_imports_by_directory_is_checked_in_that_program() {
    let dir = project(
        "module-by-dir",
        &[
            (
                "game/main.jai",
                "#import,dir \"../modules/Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
            ),
            ("modules/Shapes/module.jai", SHAPES),
            ("modules/Shapes/types.jai", TYPES),
            ("modules/Shapes/area.jai", AREA),
        ],
    );
    let (s, uri, text) = open_file(dir.path(), "modules/Shapes/area.jai");

    check_area(&s, &uri, &text);
}

#[test]
fn a_module_file_of_a_configured_project_imported_by_directory_is_checked_in_it() {
    let dir = project(
        "module-by-dir-configured",
        &[
            ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
            (
                "main.jai",
                "#import,dir \"libs/Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
            ),
            ("libs/Shapes/module.jai", SHAPES),
            ("libs/Shapes/types.jai", TYPES),
            ("libs/Shapes/area.jai", AREA),
        ],
    );
    let (s, uri, text) = open_file(dir.path(), "libs/Shapes/area.jai");

    check_area(&s, &uri, &text);
}

#[test]
fn a_module_file_a_nested_program_imports_by_name_is_checked_in_that_program() {
    let dir = project(
        "module-by-name",
        &[
            (
                "game/main.jai",
                "#import \"Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
            ),
            ("game/modules/Shapes/module.jai", SHAPES),
            ("game/modules/Shapes/types.jai", TYPES),
            ("game/modules/Shapes/area.jai", AREA),
        ],
    );
    let (s, uri, text) = open_file(dir.path(), "game/modules/Shapes/area.jai");

    check_area(&s, &uri, &text);
}

#[test]
fn a_file_no_program_reaches_still_knows_the_builtin_types() {
    let dir = project(
        "unreached-builtins",
        &[
            ("main.jai", "main :: () {}\n"),
            (
                "orphan.jai",
                "Point :: struct {\n    x: float;\n    ok: bool;\n}\n",
            ),
        ],
    );
    let (s, uri, text) = open_file(dir.path(), "orphan.jai");
    let tokens = s.semantic_tokens(&uri).unwrap();

    for name in ["float;", "bool;"] {
        assert!(
            s.hover(&uri, at(&text, name)).unwrap().is_some(),
            "no hover on {name}"
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.position == at(&text, name) && t.kind == SemanticTokenKind::Type),
            "no type token on {name}: {tokens:?}"
        );
    }
}

#[test]
fn a_module_file_no_program_reaches_is_checked_as_its_module() {
    let dir = project(
        "unreached-module",
        &[
            ("main.jai", "main :: () {}\n"),
            ("modules/Shapes/module.jai", SHAPES),
            ("modules/Shapes/types.jai", TYPES),
            ("modules/Shapes/area.jai", AREA),
        ],
    );
    let (s, uri, text) = open_file(dir.path(), "modules/Shapes/area.jai");
    let tokens = s.semantic_tokens(&uri).unwrap();

    for name in ["Shape)", "float {"] {
        assert!(
            s.hover(&uri, at(&text, name)).unwrap().is_some(),
            "no hover on {name}"
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.position == at(&text, name) && t.kind == SemanticTokenKind::Type),
            "no type token on {name}: {tokens:?}"
        );
    }
}

#[test]
fn a_module_file_a_configured_project_below_the_workspace_imports_is_checked_in_it() {
    let dir = project(
        "module-by-configured-member",
        &[
            ("game/jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
            (
                "game/main.jai",
                "#import,dir \"../modules/Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
            ),
            ("modules/Shapes/module.jai", SHAPES),
            ("modules/Shapes/types.jai", TYPES),
            ("modules/Shapes/area.jai", AREA),
        ],
    );
    let (s, uri, text) = open_file(dir.path(), "modules/Shapes/area.jai");

    check_area(&s, &uri, &text);
}
