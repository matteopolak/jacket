//! `jaic -doc_model` documents what a module's top-level `#insert` declares.

use test_support::TempDir;
use test_support::repo::stdlib;


/// The model of the module `name` in a library holding `source` as its `module.jai`.
fn model(tag: &str, source: &str) -> (TempDir, serde_json::Value) {
    let dir = TempDir::new(tag);
    let module = dir.path().join("Gen");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("module.jai"), source).unwrap();
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", stdlib())
        .arg("-import_dir")
        .arg(dir.path())
        .arg("-doc_model")
        .arg(&module)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json = serde_json::from_slice(&output.stdout).unwrap();
    (dir, json)
}

const GENERATOR: &str = r#"
Local :: struct { n: int; }

make :: () -> string {
    return "/// A point the generator made.\nPoint :: struct { x: int; at: Local; }\n\n/// Moves a point.\nmove :: (p: *Point) {}\n";
}

#insert #run make();
"#;

#[test]
fn generated_declarations_are_items_marked_generated_with_the_insert_as_origin() {
    let (dir, json) = model("doc-model-generated", GENERATOR);
    let items = json["items"].as_array().unwrap();
    let find = |name: &str| items.iter().find(|i| i["name"] == name).unwrap();
    let point = find("Point");

    assert_eq!(point["generated"], true);
    assert_eq!(point["docs"], "A point the generator made.");
    assert_eq!(find("move")["generated"], true);
    assert!(find("Local").get("generated").is_none());
    let file = point["file"].as_str().unwrap();
    let origin = dir.path().join("Gen").join("module.jai");

    assert_eq!(
        file,
        format!("{}#insert:8", origin.to_str().unwrap()),
        "{point}"
    );
    assert_eq!(json["unexpanded"].as_array().unwrap().len(), 0, "{json}");
}

#[test]
fn an_insert_that_expands_to_nothing_is_silent() {
    let (_dir, json) = model(
        "doc-model-empty",
        "make :: () -> string { return \"\"; }\n\n#insert #run make();\n\nkept :: () {}\n",
    );
    let items = json["items"].as_array().unwrap();

    assert!(items.iter().any(|i| i["name"] == "kept"));
    assert!(items.iter().all(|i| i.get("generated").is_none()));
    assert_eq!(json["unexpanded"].as_array().unwrap().len(), 0, "{json}");
}

#[test]
fn an_insert_that_fails_to_expand_is_reported_with_the_reason() {
    let (_dir, json) = model(
        "doc-model-failed",
        "make :: () -> string { return missing_name; }\n\n#insert #run make();\n",
    );
    let failed = json["unexpanded"].as_array().unwrap();

    assert_eq!(failed.len(), 1, "{json}");
    assert_eq!(failed[0]["line"], 3);
    let reason = failed[0]["reason"].as_str().unwrap();

    assert!(reason.contains("missing_name"), "{reason}");
}

#[test]
fn a_long_expansion_is_not_cut() {
    // About 100 KiB of generated procedures; the last must still be found.
    let (_dir, json) = model(
        "doc-model-long",
        "#import \"Basic\";\n\nmake :: () -> string {\n    b: String_Builder;\n    for 0..2999 print(*b, \"/// Number %.\\nnumber_% :: () {}\\n\", it, it);\n    return builder_to_string(*b);\n}\n\n#insert #run make();\n",
    );
    let items = json["items"].as_array().unwrap();

    assert!(
        items.iter().any(|i| i["name"] == "number_2999"),
        "{} items, {}",
        items.len(),
        json["unexpanded"]
    );
    assert_eq!(json["unexpanded"].as_array().unwrap().len(), 0, "{json}");
}

#[test]
fn an_insert_in_generated_text_is_followed_with_the_outer_insert_as_origin() {
    let (dir, json) = model(
        "doc-model-nested",
        "make :: () -> string {\n    return \"/// Outer.\\nOuter :: struct {}\\n\\n#insert \\\"/// Inner.\\\\nInner :: struct {}\\\\n\\\";\\n\";\n}\n\n#insert #run make();\n",
    );
    let items = json["items"].as_array().unwrap();
    let inner = items.iter().find(|i| i["name"] == "Inner").unwrap();

    assert_eq!(inner["generated"], true);
    assert_eq!(inner["docs"], "Inner.");
    let origin = dir.path().join("Gen").join("module.jai");

    assert!(
        inner["file"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{}#insert:", origin.to_str().unwrap())),
        "{inner}"
    );
    assert!(items.iter().any(|i| i["name"] == "Outer"));
}

#[test]
fn an_insert_that_inserts_itself_is_a_warning_not_a_silent_stop() {
    let (_dir, json) = model(
        "doc-model-cycle",
        "make :: () -> string { return \"#insert #run make();\\n\"; }\n\n#insert #run make();\n",
    );
    let failed = json["unexpanded"].as_array().unwrap();

    assert!(!failed.is_empty(), "{json}");
    assert!(
        failed[0]["reason"].as_str().unwrap().contains("nested"),
        "{json}"
    );
}

/// The model of `Gen`, whose insert asks `Thing` for its text, with `Thing` in `modules` and
/// jaic told where by `flags`.
fn model_using_thing(tag: &str, thing: &str, flags: impl FnOnce(&std::path::Path) -> [String; 2]) {
    let dir = TempDir::new(tag);
    let module = dir.path().join("Gen");
    let found = dir.path().join("elsewhere");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::create_dir_all(found.join(thing)).unwrap();
    std::fs::write(
        found.join(thing).join("module.jai"),
        "declaration :: () -> string { return \"FROM_THING :: 1;\"; }\n",
    )
    .unwrap();
    std::fs::write(
        module.join("module.jai"),
        format!("T :: #import \"{thing}\";\n\n#insert #run T.declaration();\n"),
    )
    .unwrap();
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", stdlib())
        .args(flags(&found))
        .arg("-doc_model")
        .arg(&module)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(json["unexpanded"].as_array().unwrap().len(), 0, "{json}");
    assert!(
        json["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["name"] == "FROM_THING"),
        "{json}"
    );
}

#[test]
fn an_insert_finds_a_library_of_a_bindings_dir() {
    let platform = jaic::target::Target::host().bindings_platform().unwrap();

    model_using_thing("doc-model-bindings", "Extensions/Bindings/Thing", |dir| {
        [
            "-bindings_dir".into(),
            format!("{platform}={}", dir.display()),
        ]
    });
}

#[test]
fn an_insert_finds_a_module_of_its_package_import_dir() {
    model_using_thing("doc-model-package", "Thing", |dir| {
        // The package is the library's own folder.
        let package = dir.parent().unwrap().join("Gen");

        [
            "-package_import_dir".into(),
            format!("{}={}", package.display(), dir.display()),
        ]
    });
}

#[test]
fn a_foreign_call_of_an_insert_says_the_doc_build_runs_none() {
    let (_dir, json) = model(
        "doc-model-foreign",
        "zlib :: #library,system \"libz\";\nzlibVersion :: () -> *u8 #foreign zlib;\n\n\
         make :: () -> string { zlibVersion(); return \"a :: 1;\\n\"; }\n\n#insert #run make();\n",
    );
    let reason = json["unexpanded"][0]["reason"].as_str().unwrap();

    assert!(
        reason
            .contains("`jacket doc` does not run foreign code, so `zlibVersion` cannot be called"),
        "{reason}"
    );
    assert!(!reason.contains("was not found"), "{reason}");
}

/// `-doc_comments` follows an alias into a library built in a `-bindings_dir`.
#[test]
fn an_alias_of_a_built_library_has_its_docs() {
    let dir = TempDir::new("doc-comments-bindings");
    let platform = jaic::target::Target::host().bindings_platform().unwrap();
    let write = |name: &str, text: &str| {
        let path = dir.path().join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };

    write(
        "built/Extensions/Bindings/Thing/module.jai",
        "/// Does the thing.\nthing :: () {}\n",
    );
    write(
        "Gen/module.jai",
        "Lib :: #import \"Extensions/Bindings/Thing\";\nalias :: Lib.thing;\n",
    );
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", stdlib())
        .arg("-bindings_dir")
        .arg(format!("{platform}={}", dir.path().join("built").display()))
        .arg("-doc_comments")
        .arg(dir.path().join("Gen"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);

    assert!(said.contains("Does the thing."), "{said}");
}

/// The module being documented is imported by its path, which is written into a string: a folder
/// name with a backslash in it (every path, on Windows) must not read as an escape.
#[cfg(unix)]
#[test]
fn an_insert_of_a_module_in_a_folder_with_a_backslash_is_followed() {
    let dir = TempDir::new("doc-model-slash");
    let module = dir.path().join("back\\Under").join("Gen");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("module.jai"), "#insert \"a :: 1;\";\n").unwrap();
    // No `-import_dir` holds it, so it is imported by its path.
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", stdlib())
        .arg("-doc_model")
        .arg(&module)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(json["unexpanded"].as_array().unwrap().len(), 0, "{json}");
}
