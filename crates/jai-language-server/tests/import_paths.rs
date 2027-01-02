//! A sweep of `#import` / `#load` handling in a real project folder: navigation and hover on
//! the strings, module-name completion, `#import,file` / `#import,dir`, `../` loads, module
//! folders from `jacket.toml`, `Name.jai` against `Name/module.jai`, paths with spaces, and a
//! missing module's diagnostic and quick fix.
use std::path::PathBuf;
use std::sync::Arc;

use jai_language_server::Environment;
use test_support::lsp::server::{Doc, Expect::*, Server, Setup};

fn errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect()
}

fn goes_to(server: &mut Server, doc: &Doc, cursor: &str, suffix: &str) {
    let found = server.definition(doc, cursor);

    assert!(
        found.len() == 1 && found[0].uri.ends_with(suffix),
        "{cursor}: {found:?} (wanted {suffix}); {:?}",
        server.diagnostics(doc)
    );
}

/// The project `files`, with its `file` open from disk.
fn open_disk(files: &[(&str, &str)], file: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().project(files).start();
    let doc = server.open_disk(file);

    (server, doc)
}

#[test]
fn imports_and_loads_resolve_through_every_kind_of_path() {
    let main = "#import \"Basic\";\n#import \"Single\";\n#import \"Folder\";\n#import \"Vendored\";\n\
        #import,file \"lib/rel.jai\";\n#import,dir \"dirmod\";\n#load \"with space/spaced.jai\";\n\
        #import \"Spaced Dir\";\n\
        main :: () { print(\"%\\n\", single_value + folder_value + vendored_value + rel_value + dir_value + spaced_value + spaced_dir_value); }\n";
    let (mut server, doc) = open_disk(
        &[
            ("jacket.toml", "[project]\nimport-path = [\"vendor\"]\n"),
            ("src/main.jai", main),
            ("src/modules/Single.jai", "single_value :: 1;\n"),
            ("src/modules/Folder/module.jai", "folder_value :: 2;\n"),
            ("vendor/Vendored.jai", "vendored_value :: 3;\n"),
            ("src/lib/rel.jai", "rel_value :: 4;\n"),
            ("src/dirmod/module.jai", "dir_value :: 5;\n"),
            ("src/with space/spaced.jai", "spaced_value :: 6;\n"),
            (
                "src/modules/Spaced Dir/module.jai",
                "spaced_dir_value :: 7;\n",
            ),
        ],
        "src/main.jai",
    );

    assert_eq!(errors(&mut server, &doc), Vec::<String>::new());

    for (cursor, suffix) in [
        ("\"S|ingle\"", "/src/modules/Single.jai"),
        ("\"F|older\"", "/src/modules/Folder/module.jai"),
        ("\"V|endored\"", "/vendor/Vendored.jai"),
        ("\"l|ib/rel.jai\"", "/src/lib/rel.jai"),
        ("\"d|irmod\"", "/src/dirmod/module.jai"),
        ("\"w|ith space/spaced.jai\"", "/src/with%20space/spaced.jai"),
        ("\"S|paced Dir\"", "/src/modules/Spaced%20Dir/module.jai"),
    ] {
        goes_to(&mut server, &doc, cursor, suffix);
    }

    let links = server.document_links(&doc);

    assert_eq!(links.len(), 8, "{links:?}");
}

#[test]
fn load_with_parent_directory_segments() {
    let main = "#import \"Basic\";\n#load \"../shared/util.jai\";\nmain :: () { print(\"%\\n\", util_value); }\n";
    let files = [
        ("app/main.jai", main),
        (
            "shared/util.jai",
            "#load \"more.jai\";\nutil_value :: more_value + 1;\n",
        ),
        ("shared/more.jai", "more_value :: 1;\n"),
    ];
    let (mut server, doc) = open_disk(&files, "app/main.jai");

    assert_eq!(errors(&mut server, &doc), Vec::<String>::new());
    assert_eq!(server.diagnostics(&doc), vec![]);
    goes_to(
        &mut server,
        &doc,
        "\".|./shared/util.jai\"",
        "/shared/util.jai",
    );
    // The loaded file is checked as part of the program that loads it.
    let (mut server, util) = open_disk(&files, "shared/util.jai");

    assert_eq!(errors(&mut server, &util), Vec::<String>::new());
    goes_to(&mut server, &util, "\"m|ore.jai\"", "/shared/more.jai");
}

#[test]
fn hover_on_a_module_string_names_the_file() {
    let main =
        "#import \"Basic\";\n#import \"Single\";\nmain :: () { print(\"%\\n\", single_value); }\n";
    let (mut server, doc) = open_disk(
        &[
            ("main.jai", main),
            ("modules/Single.jai", "single_value :: 1;\n"),
        ],
        "main.jai",
    );

    server
        .hover(&doc, "\"Si|ngle\"")
        .check(&[Has("modules/Single.jai")]);
}

#[test]
fn completion_inside_an_import_string_lists_modules() {
    let main = "#import \"Basic\";\n#import \"\";\nmain :: () { }\n";
    let files = [
        ("main.jai", main),
        ("modules/Single.jai", "single_value :: 1;\n"),
        ("modules/Folder/module.jai", "folder_value :: 2;\n"),
    ];
    let (mut server, doc) = open_disk(&files, "main.jai");

    server
        .completion(&doc, "\"|\";")
        .check(&["Single", "Folder", "Basic", "String"], &[]);

    // Completing a partial name inside the string filters and replaces the word.
    let partial = "#import \"Basic\";\n#import \"Sing\";\nmain :: () { }\n";
    let (mut server, doc) = Setup::stdlib().project(&files).open(partial);

    server.completion(&doc, "Sing|").check(&["Single"], &[]);
}

#[test]
fn missing_module_is_reported_with_a_quick_fix_to_the_closest_name() {
    let main = "#import \"Basic\";\n#import \"Singel\";\nmain :: () { }\n";
    let (mut server, doc) = open_disk(
        &[
            ("main.jai", main),
            ("modules/Single.jai", "single_value :: 1;\n"),
        ],
        "main.jai",
    );
    let diagnostics = server.diagnostics(&doc);
    let missing = diagnostics
        .iter()
        .find(|d| d.message.contains("module `Singel` not found"))
        .unwrap_or_else(|| panic!("{diagnostics:?}"));

    assert_eq!(missing.code, "check");
    let actions = server.code_actions(&doc, "S|ingel");
    let fix = actions
        .iter()
        .find(|a| a.kind.as_deref() == Some("quickfix") && a.title.contains("Single"))
        .unwrap_or_else(|| panic!("{actions:?}"));
    let edits: Vec<_> = fix.edits.values().flatten().collect();

    assert_eq!(edits.len(), 1, "{fix:?}");
    assert_eq!(edits[0].text, "Single");
    assert_eq!(edits[0].range, doc.range("|Singel|"));
}

/// A test program of a library inside the standard library does not search the library's
/// folder: `Extensions/Pkg/tests` importing `Pkg` gets the base module, not the extension.
#[test]
fn stdlib_library_tests_import_the_base_module_of_the_same_name() {
    let main = "P :: #import \"Pkg\";\nmain :: () { x := P.base_value; }\n";
    let mut fs = jaic::sema::VirtualFs::default();

    for (path, text) in [
        ("/std/prelude/module.jai", ""),
        ("/std/Pkg/module.jai", "base_value :: 1;\n"),
        ("/std/Extensions/Pkg/module.jai", "extension_value :: 2;\n"),
        ("/std/Extensions/Pkg/tests/use.jai", main),
    ] {
        fs.insert(path, text.as_bytes());
    }

    let environment = Environment {
        services: None,
        fs: Arc::new(fs),
        options: Arc::new(|_| {
            let mut options = jaic::sema::Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            options.import_paths = vec![PathBuf::from("/std")];
            options.preload = Some(PathBuf::from("/std/prelude/module.jai"));
            options
        }),
    };
    let mut server = Setup::environment(environment).start();
    let doc = server.open("/std/Extensions/Pkg/tests/use.jai", main);

    assert_eq!(errors(&mut server, &doc), Vec::<String>::new());
    goes_to(&mut server, &doc, "\"P|kg\"", "/std/Pkg/module.jai");
}
