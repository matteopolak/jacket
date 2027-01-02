//! Ours: a file of a module no entry sits beside is answered in the program that imports the
//! module, and one no program reaches still knows the builtin types and its own module.
use jai_language_server::SemanticTokenKind;
use test_support::lsp::server::{Doc, Expect::Is, Server, Setup};

const SHAPES: &str = "#load \"types.jai\";\n#load \"area.jai\";\n";
const TYPES: &str = "Shape :: struct {\n    width: float;\n    solid: bool;\n}\n";
const AREA: &str = "area :: (shape: Shape) -> float {\n    return shape.width;\n}\n";

/// A server with `files` as its project and `name` of them open.
fn opened(files: &[(&str, &str)], name: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().project(files).start();
    let doc = server.open_disk(name);

    (server, doc)
}

const SHAPE_HOVER: &str = "#scope_export Shape :: struct { width: float32; solid: bool; }\n\
    size 8, align 4 (3 bytes of padding)";

const FLOAT_HOVER: &str = "float :: float32\nsize 4, align 4";
const BOOL_HOVER: &str = "bool :: Type\nsize 1, align 1";

/// Each of `names` has the hover given with it and is colored as a type.
fn check_types(server: &mut Server, doc: &Doc, names: &[(&str, &str)]) {
    let tokens = server.semantic_tokens(doc);

    for &(name, hover) in names {
        server.hover(doc, name).check(&[Is(hover)]);

        let want = doc.position(name);

        assert!(
            tokens
                .iter()
                .any(|t| t.position == want && t.kind == SemanticTokenKind::Type),
            "no type token on {name} in\n{}\n{tokens:?}",
            doc.text()
        );
    }
}

fn check_area(server: &mut Server, area: &Doc) {
    let unknown: Vec<_> = server
        .diagnostics(area)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect();

    assert_eq!(unknown, Vec::<String>::new(), "{}", area.text());
    check_types(
        server,
        area,
        &[("Shape)", SHAPE_HOVER), ("float {", FLOAT_HOVER)],
    );
}

#[test]
fn a_module_file_a_nested_program_imports_by_directory_is_checked_in_that_program() {
    let files = [
        (
            "game/main.jai",
            "#import,dir \"../modules/Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
        ),
        ("modules/Shapes/module.jai", SHAPES),
        ("modules/Shapes/types.jai", TYPES),
        ("modules/Shapes/area.jai", AREA),
    ];
    let (mut server, area) = opened(&files, "modules/Shapes/area.jai");

    check_area(&mut server, &area);
}

#[test]
fn a_module_file_of_a_configured_project_imported_by_directory_is_checked_in_it() {
    let files = [
        ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
        (
            "main.jai",
            "#import,dir \"libs/Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
        ),
        ("libs/Shapes/module.jai", SHAPES),
        ("libs/Shapes/types.jai", TYPES),
        ("libs/Shapes/area.jai", AREA),
    ];
    let (mut server, area) = opened(&files, "libs/Shapes/area.jai");

    check_area(&mut server, &area);
}

#[test]
fn a_module_file_a_nested_program_imports_by_name_is_checked_in_that_program() {
    let files = [
        (
            "game/main.jai",
            "#import \"Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
        ),
        ("game/modules/Shapes/module.jai", SHAPES),
        ("game/modules/Shapes/types.jai", TYPES),
        ("game/modules/Shapes/area.jai", AREA),
    ];
    let (mut server, area) = opened(&files, "game/modules/Shapes/area.jai");

    check_area(&mut server, &area);
}

#[test]
fn a_file_no_program_reaches_still_knows_the_builtin_types() {
    let files = [
        ("main.jai", "main :: () {}\n"),
        (
            "orphan.jai",
            "Point :: struct {\n    x: float;\n    ok: bool;\n}\n",
        ),
    ];
    let (mut server, orphan) = opened(&files, "orphan.jai");

    check_types(
        &mut server,
        &orphan,
        &[("float;", FLOAT_HOVER), ("bool;", BOOL_HOVER)],
    );
}

#[test]
fn a_module_file_no_program_reaches_is_checked_as_its_module() {
    let files = [
        ("main.jai", "main :: () {}\n"),
        ("modules/Shapes/module.jai", SHAPES),
        ("modules/Shapes/types.jai", TYPES),
        ("modules/Shapes/area.jai", AREA),
    ];
    let (mut server, area) = opened(&files, "modules/Shapes/area.jai");

    check_types(
        &mut server,
        &area,
        &[("Shape)", SHAPE_HOVER), ("float {", FLOAT_HOVER)],
    );
}

#[test]
fn a_module_file_a_configured_project_below_the_workspace_imports_is_checked_in_it() {
    let files = [
        ("game/jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
        (
            "game/main.jai",
            "#import,dir \"../modules/Shapes\";\nmain :: () { shape: Shape; area(shape); }\n",
        ),
        ("modules/Shapes/module.jai", SHAPES),
        ("modules/Shapes/types.jai", TYPES),
        ("modules/Shapes/area.jai", AREA),
    ];
    let (mut server, area) = opened(&files, "modules/Shapes/area.jai");

    check_area(&mut server, &area);
}
