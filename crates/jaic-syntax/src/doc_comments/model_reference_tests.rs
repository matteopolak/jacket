//! Which names a declaration's text refers to, and which declarations of a name the model keeps.
use super::super::refs::type_paths;
use super::tests::library;
use super::*;

/// The model lists constants, so a reference to a public variable leads to no page; it is marked
/// as one that needs none.
#[test]
fn a_reference_to_a_public_variable_needs_no_page() {
    let dir = library(
        "variable-default",
        &[
            (
                "module.jai",
                "Other :: #import,file \"other.jai\";\nuse :: (seed: int = Other.default_seed, limit: int = Other.LIMIT) {}\n",
            ),
            ("other.jai", "default_seed: int = 4;\nLIMIT :: 9;\n"),
        ],
    );
    let model = module(&dir, Path::new("/nowhere"));
    let procedure = model.items.iter().find(|i| i.name == "use").unwrap();
    let params = &procedure.overloads[0].params;
    let private = |at: usize, path: &str| {
        params[at]
            .refs
            .iter()
            .find(|r| r.path == path)
            .map(|r| r.private)
    };

    assert_eq!(private(0, "Other.default_seed"), Some(true));
    assert_eq!(private(1, "Other.LIMIT"), Some(false));
}

#[test]
fn comments_in_a_member_are_not_declaration_references() {
    assert_eq!(
        type_paths(
            "struct {\n    target: *Name; // the symlink to follow\n    /* index */ other: Other;\n}"
        ),
        [vec!["struct"], vec!["Name"], vec!["Other"]]
    );
}

#[test]
fn cast_modifiers_are_not_declaration_references() {
    let named = |text: &str, name: &str| type_paths(text).contains(&vec![name.to_owned()]);

    assert!(!named("cast,trunc(*void) -1", "trunc"));
    assert!(!named("xx , no_check Limit", "no_check"));
    assert!(named("xx , no_check Limit", "Limit"));
    assert!(named("cast(Limit) trunc", "trunc"));
    assert!(named("forecast,trunc", "trunc"));
}

#[test]
fn library_modifiers_are_not_declaration_references() {
    let named = |text: &str, name: &str| type_paths(text).contains(&vec![name.to_owned()]);

    assert!(!named("#library,system \"SDL2\"", "system"));
    assert!(!named("#library , no_dll \"x\"", "no_dll"));
    assert!(!named("#system_library,link_always \"c\"", "link_always"));
    assert!(!named("#library,system,no_dll \"x\"", "no_dll"));
    assert!(named("system", "system"));
    assert!(named("#library,system Lib", "Lib"));
}

#[test]
fn a_name_that_is_a_procedure_on_one_system_and_a_type_on_another_keeps_both() {
    let dir = library(
        "branch-kinds",
        &[(
            "module.jai",
            "#if OS == .LINUX {\n    mount :: (path: string) -> int { return 0; }\n} else {\n    mount :: struct { id: int; }\n}\nMount_Handle :: *mount;\n",
        )],
    );
    let model = module(&dir, &dir);
    let mount = model.items.iter().find(|i| i.name == "mount").unwrap();
    let kinds: Vec<&str> = std::iter::once(mount.kind)
        .chain(mount.variants.iter().map(|v| v.kind))
        .collect();

    assert_eq!(kinds, ["procedure", "struct"]);
    let handle = model
        .items
        .iter()
        .find(|i| i.name == "Mount_Handle")
        .unwrap();

    assert!(handle.refs.iter().any(|r| r.path == "mount"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn links_in_the_docs_a_re_export_inherits_may_name_what_its_target_declares() {
    let dir = library(
        "reexported",
        &[
            (
                "std/Facade/module.jai",
                "Api :: #import \"internal/api\";\nHop :: Api.Hop;\n",
            ),
            (
                "std/internal/api/module.jai",
                "Level :: 41;\n// An option at [Level]; see [Gone_one].\nHop :: 1;\n",
            ),
        ],
    );
    let stdlib = dir.join("std");
    let model = module(&stdlib.join("Facade"), &stdlib);
    let json = to_json(&model, &|_| None);
    let tail = json.split("\"unresolved\":").nth(1).unwrap();

    assert!(
        tail.contains("[Gone_one]") && !tail.contains("[Level]"),
        "{tail}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_module_documents_the_library_declarations_it_passes_on() {
    let dir = library(
        "passed-on-declarations",
        &[
            (
                "std/Hash/module.jai",
                "// Hashes.\n\nusing,except(LEFT_OUT) Bindings :: #import \"Extensions/Bindings/XHash\";\n\n// Ours.\nstart :: () {}\n\n#scope_module\n\nusing Other :: #import \"Extensions/Bindings/Other\";\n",
            ),
            (
                "any/Extensions/Bindings/XHash/module.jai",
                "// xhash 1.0.\n\n#load \"declarations.jai\";\n",
            ),
            (
                "any/Extensions/Bindings/XHash/declarations.jai",
                "// The version.\nVERSION :: 7;\nLEFT_OUT :: 1;\nstart :: () #foreign lib;\nstop :: () #foreign lib;\n\n#scope_file\n\nlib :: #library \"xhash\";\n",
            ),
            ("any/Extensions/Bindings/Other/module.jai", "HIDDEN :: 1;\n"),
        ],
    );
    let stdlib = dir.join("std");
    let model = module_expanding(
        &stdlib.join("Hash"),
        &stdlib,
        &[dir.join("any")],
        &mut |_, _| Err(String::new()),
    );
    let names: Vec<&str> = model.items.iter().map(|i| i.name.as_str()).collect();

    assert_eq!(names, ["start", "VERSION", "stop"]);
    assert_eq!(model.docs, "Hashes.");
    assert_eq!(model.items[0].overloads.len(), 1);
    assert_eq!(model.items[1].docs, "The version.");
    let _ = std::fs::remove_dir_all(&dir);
}
