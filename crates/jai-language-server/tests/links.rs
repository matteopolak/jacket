//! Go to definition and document links on `#load` / `#import`, resolved as the compiler does.
use jai_language_server::{DocumentUri, Position, Session};
use test_support::lsp::{at_offset, file_uri, session, stdlib};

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

fn open_all() -> Session {
    let mut s = session();
    let files = [
        ("main.jai", MAIN),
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
        s.open(file_uri(&format!("/lsp-links-test/{path}")), 1, text.into())
            .unwrap();
    }

    s
}

fn target(s: &Session, position: Position) -> (String, Position) {
    let found = s
        .definition(&file_uri("/lsp-links-test/main.jai"), position)
        .unwrap();

    assert_eq!(
        found.len(),
        1,
        "at {position:?}: {found:?}; diagnostics: {:?}",
        s.diagnostics(&file_uri("/lsp-links-test/main.jai"))
    );
    (found[0].uri.clone(), found[0].range.start)
}

#[test]
fn import_and_load_strings_go_to_the_file_the_compiler_reads() {
    let s = open_all();
    let basic = DocumentUri::from_path(&stdlib().join("Basic/module.jai"))
        .unwrap()
        .as_str()
        .to_owned();
    let start = Position::default();

    for (marker, expected) in [
        ("\"Basic\";\nB", basic.clone()),
        (
            "\"Mine\"",
            file_uri("/lsp-links-test/modules/Mine.jai").as_str().into(),
        ),
        // `Name.jai` comes before `Name/module.jai`.
        (
            "\"Both\"",
            file_uri("/lsp-links-test/modules/Both.jai").as_str().into(),
        ),
        (
            "\"lib/helper.jai\"",
            file_uri("/lsp-links-test/lib/helper.jai").as_str().into(),
        ),
        (
            "\"pkg\"",
            file_uri("/lsp-links-test/pkg/module.jai").as_str().into(),
        ),
        (
            "\"part.jai\"",
            file_uri("/lsp-links-test/part.jai").as_str().into(),
        ),
    ] {
        assert_eq!(
            target(&s, at_offset(MAIN, marker, 2)),
            (expected, start),
            "{marker}"
        );
    }

    // The directive itself links too.
    assert_eq!(
        target(&s, at_offset(MAIN, "#load", 1)),
        (file_uri("/lsp-links-test/part.jai").as_str().into(), start)
    );
    // A module the compiler cannot find has no target.
    assert_eq!(
        s.definition(
            &file_uri("/lsp-links-test/main.jai"),
            at_offset(MAIN, "\"Missing\"", 2)
        )
        .unwrap(),
        [] as [jai_language_server::Location; 0]
    );
}

#[test]
fn document_links_span_the_strings() {
    let s = open_all();
    let links = s
        .document_links(&file_uri("/lsp-links-test/main.jai"))
        .unwrap();

    assert_eq!(links.len(), 7, "{links:?}");
    let (range, target) = &links[6];

    assert_eq!(range.start, at_offset(MAIN, "\"part.jai\"", 0));
    assert_eq!(range.end, at_offset(MAIN, "\"part.jai\"", 10));
    assert_eq!(target, file_uri("/lsp-links-test/part.jai").as_str());
}

#[test]
fn module_names_and_reexported_symbols_go_to_their_declarations() {
    let s = open_all();
    let diagnostics = s
        .diagnostics(&file_uri("/lsp-links-test/main.jai"))
        .unwrap();

    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(
        diagnostics[0]
            .message
            .contains("module `Missing` not found")
    );
    let basic = DocumentUri::from_path(&stdlib().join("Basic/module.jai"))
        .unwrap()
        .as_str()
        .to_owned();

    // `B` of `B.print`: the module's entry file.
    assert_eq!(
        target(&s, at_offset(MAIN, "B.print", 0)),
        (basic.clone(), Position::default())
    );

    let scalar = DocumentUri::from_path(&stdlib().join("Basic/scalar.jai"))
        .unwrap()
        .as_str()
        .to_owned();

    // A call goes to the overload it calls, in the file of the module that declares it.
    let call = s
        .definition(
            &file_uri("/lsp-links-test/main.jai"),
            at_offset(MAIN, "B.print(", 3),
        )
        .unwrap();

    assert_eq!(call.len(), 1, "{call:?}");
    assert_eq!(call[0].uri, scalar, "{call:?}");

    // A name that is not called goes to every overload, each in Basic's own files.
    let name = s
        .definition(
            &file_uri("/lsp-links-test/main.jai"),
            at_offset(MAIN, "B.print;", 3),
        )
        .unwrap();
    let folder = basic.trim_end_matches("module.jai");

    assert!(name.len() > 1, "{name:?}");
    assert!(
        name.iter().all(|l| l.uri.as_str().starts_with(folder)),
        "{name:?}"
    );

    // `deep` reaches main through Mine's exported `using Inner :: #import`.
    assert_eq!(
        target(&s, at_offset(MAIN, "deep()", 1)),
        (
            file_uri("/lsp-links-test/modules/inner.jai")
                .as_str()
                .into(),
            Position::default()
        )
    );

    // Names of modules imported with a plain `#import` (not merged: each has its own scope).
    for (marker, file) in [
        ("mine_value", "modules/Mine.jai"),
        ("both_value", "modules/Both.jai"),
        ("helper_value", "lib/helper.jai"),
        ("pkg_value", "pkg/module.jai"),
        ("part_value", "part.jai"),
    ] {
        assert_eq!(
            target(&s, at_offset(MAIN, marker, 1)).0,
            file_uri(&format!("/lsp-links-test/{file}")).as_str(),
            "{marker}"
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
    let mut s = session();
    let declarations = stdlib()
        .parent()
        .unwrap()
        .join("bindings/any/Extensions/Bindings/Tiny/module.jai");
    let declarations = DocumentUri::from_path(&declarations).unwrap();
    let main = file_uri("/lsp-links-test/main.jai");
    let text = "#import \"Extensions/Bindings/Tiny\";\nmain :: () { value: int = WHICH; }\n";

    s.open(declarations.clone(), 1, "WHICH :: 5;\n".into())
        .unwrap();
    s.open(main.clone(), 1, text.into()).unwrap();

    for marker in ["\"Extensions", "WHICH"] {
        let (uri, _) = target(&s, at_offset(text, marker, 1));

        assert_eq!(uri, declarations.as_str(), "{marker}");
    }
}
