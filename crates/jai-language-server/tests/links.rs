//! Go to definition and document links on `#load` / `#import`, resolved as the compiler does.
use jai_language_server::{DocumentUri, Position, Session};
use test_support::lsp::server::{Doc, Location, Server, Setup};
use test_support::lsp::{file_uri, stdlib};

const MAIN: &str = r#"#import "Basic";
B :: #import "Basic";
#import "Mine";
#import "Both";
#import,file "lib/helper.jai";
#import,dir "pkg";
#load "part.jai";
#import "Missing";
printer :: B.print;
main :: () {
    B.print("%\n", deep());
    print("%\n", helper_value + pkg_value + part_value + mine_value + both_value);
}
"#;

/// A server with `MAIN` and the files it names open.
fn open_all() -> (Server, Doc) {
    let (mut server, main) = Setup::stdlib().open(MAIN);
    let files = [
        (
            "modules/Mine.jai",
            "mine_value :: 1;\nusing Inner :: #import,file \"inner.jai\";\n",
        ),
        ("modules/inner.jai", "deep :: () -> int { return 7; }\n"),
        ("modules/Both.jai", "both_value :: 2;\n"),
        ("modules/Both/module.jai", "both_value :: 3;\n"),
        ("lib/helper.jai", "helper_value :: 4;\n"),
        ("pkg/module.jai", "pkg_value :: 5;\n"),
        ("part.jai", "part_value :: 6;\n"),
    ];

    for (path, text) in files {
        server.open(path, text);
    }

    (server, main)
}

/// The one place `cursor` of `doc` goes to.
#[track_caller]
fn target(server: &mut Server, doc: &Doc, cursor: &str) -> (String, Position) {
    let found = server.definition(doc, cursor);

    assert_eq!(
        found.len(),
        1,
        "at {cursor:?} of:\n{}\n{found:?}; diagnostics: {:?}",
        doc.text(),
        server.diagnostics(doc)
    );
    (found[0].uri.clone(), found[0].range.start)
}

#[test]
fn import_and_load_strings_go_to_the_file_the_compiler_reads() {
    let (mut server, main) = open_all();
    let basic = DocumentUri::from_path(&stdlib().join("Basic/module.jai"))
        .unwrap()
        .as_str()
        .to_owned();
    let start = Position::default();

    for (cursor, expected) in [
        ("\"B|asic\";\nB", basic),
        ("\"M|ine\"", server.uri("modules/Mine.jai")),
        // `Name.jai` comes before `Name/module.jai`.
        ("\"B|oth\"", server.uri("modules/Both.jai")),
        ("\"l|ib/helper.jai\"", server.uri("lib/helper.jai")),
        ("\"p|kg\"", server.uri("pkg/module.jai")),
        ("\"p|art.jai\"", server.uri("part.jai")),
    ] {
        assert_eq!(
            target(&mut server, &main, cursor),
            (expected, start),
            "{cursor}\n{MAIN}"
        );
    }

    // The directive itself links too.
    let part = server.uri("part.jai");

    assert_eq!(
        target(&mut server, &main, "#|load"),
        (part, start),
        "{MAIN}"
    );
    // A module the compiler cannot find has no target.
    assert_eq!(
        server.definition(&main, "\"M|issing\""),
        [] as [Location; 0],
        "{MAIN}"
    );
}

#[test]
fn document_links_span_the_strings() {
    let (mut server, main) = open_all();
    let links = server.document_links(&main);

    assert_eq!(links.len(), 7, "{MAIN}\n{links:?}");
    let (range, target) = &links[6];

    assert_eq!(range.start, main.position("|\"part.jai\""), "{MAIN}");
    assert_eq!(range.end, main.position("\"part.jai\"|"), "{MAIN}");
    assert_eq!(*target, server.uri("part.jai"), "{MAIN}");
}

#[test]
fn module_names_and_reexported_symbols_go_to_their_declarations() {
    let (mut server, main) = open_all();
    let diagnostics = server.diagnostics(&main);

    assert_eq!(diagnostics.len(), 1, "{MAIN}\n{diagnostics:?}");
    assert!(
        diagnostics[0]
            .message
            .contains("module `Missing` not found"),
        "{MAIN}\n{diagnostics:?}"
    );
    let basic = DocumentUri::from_path(&stdlib().join("Basic/module.jai"))
        .unwrap()
        .as_str()
        .to_owned();

    // `B` of `B.print`: the module's entry file.
    assert_eq!(
        target(&mut server, &main, "|B.print;"),
        (basic.clone(), Position::default()),
        "{MAIN}"
    );

    let scalar = DocumentUri::from_path(&stdlib().join("Basic/scalar.jai"))
        .unwrap()
        .as_str()
        .to_owned();

    // A call goes to the overload it calls, in the file of the module that declares it.
    let call = server.definition(&main, "B.p|rint(");

    assert_eq!(call.len(), 1, "{MAIN}\n{call:?}");
    assert_eq!(call[0].uri, scalar, "{MAIN}\n{call:?}");

    // A name that is not called goes to every overload, each in Basic's own files.
    let name = server.definition(&main, "B.p|rint;");
    let folder = basic.trim_end_matches("module.jai");

    assert!(name.len() > 1, "{MAIN}\n{name:?}");
    assert!(
        name.iter().all(|l| l.uri.starts_with(folder)),
        "{MAIN}\n{name:?}"
    );

    // `deep` reaches main through Mine's exported `using Inner :: #import`.
    let inner = server.uri("modules/inner.jai");

    assert_eq!(
        target(&mut server, &main, "d|eep()"),
        (inner, Position::default()),
        "{MAIN}"
    );

    // Names of modules imported with a plain `#import` (not merged: each has its own scope).
    for (cursor, file) in [
        ("m|ine_value", "modules/Mine.jai"),
        ("b|oth_value", "modules/Both.jai"),
        ("h|elper_value", "lib/helper.jai"),
        ("p|kg_value", "pkg/module.jai"),
        ("p|art_value", "part.jai"),
    ] {
        let expected = server.uri(file);

        assert_eq!(
            target(&mut server, &main, cursor).0,
            expected,
            "{cursor}\n{MAIN}"
        );
    }
}

#[test]
fn document_links_share_import_options_within_one_request() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = Arc::new(AtomicUsize::new(0));
    let mut environment = test_support::lsp::environment();
    let options = environment.options;
    let counted = calls.clone();

    environment.options = Arc::new(move |path| {
        counted.fetch_add(1, Ordering::Relaxed);
        options(path)
    });
    let mut s = Session::new(jai_language_server::Limits::default(), environment);
    let uri = file_uri("/link-options/main.jai");

    s.open(
        uri.clone(),
        1,
        "#import \"A\"; #import \"B\"; #load \"part.jai\";".into(),
    )
    .unwrap();

    for path in ["modules/A.jai", "modules/B.jai", "part.jai"] {
        s.open(file_uri(&format!("/link-options/{path}")), 1, String::new())
            .unwrap();
    }

    assert_eq!(s.document_links(&uri).unwrap().len(), 3);
    calls.store(0, Ordering::Relaxed);
    assert_eq!(s.document_links(&uri).unwrap().len(), 3);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "one import-path lookup for the whole request"
    );
}

/// The declarations of a library's default version are beside the standard library.
#[test]
fn an_import_of_a_library_goes_to_the_declarations_the_compiler_reads() {
    let mut server = Setup::stdlib().start();
    let declarations = stdlib()
        .parent()
        .unwrap()
        .join("bindings/any/Extensions/Bindings/Tiny/module.jai");
    let text = "#import \"Extensions/Bindings/Tiny\";\nmain :: () { value: int = WHICH; }\n";

    // Both are opened by a path: an absolute one stays as it is.
    let declarations = server.open(declarations.to_str().unwrap(), "WHICH :: 5;\n");
    let main = server.open("main.jai", text);

    for cursor in ["\"|Extensions", "W|HICH"] {
        let (uri, _) = target(&mut server, &main, cursor);

        assert_eq!(uri, declarations.uri(), "{cursor}\n{text}");
    }
}
