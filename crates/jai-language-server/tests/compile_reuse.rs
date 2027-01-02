//! A compile is reused while only buffers it never read change.
use std::sync::Arc;

use jai_language_server::{DiagnosticSeverity, DocumentUri, Session, TextChange};
use jaic::sema::SharedFs;
use jaic::shared::Lock;
use test_support::lsp::server::{Doc, Server, Setup};
use test_support::lsp::{project, session, settle, uri_of, workspace_session};

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

/// The errors of `uri` (lints left out).
fn messages(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message)
        .collect()
}

#[test]
fn typing_in_one_program_does_not_recompile_another() {
    let a = "main :: () { x := 1; }\n";
    let b = "main :: () { y := 2; }\n";
    let dir = project("reuse-two", &[("a.jai", a), ("b.jai", b)]);
    let (ua, ub) = (uri_of(&dir.join("a.jai")), uri_of(&dir.join("main.jai")));
    let mut s = session();

    s.open(ua.clone(), 1, a.into()).unwrap();
    s.open(ub.clone(), 1, b.into()).unwrap();
    assert!(messages(&s, &ua).is_empty());
    assert!(messages(&s, &ub).is_empty());
    let (compiled, _) = s.compile_counts();

    for version in 2..6 {
        replace(&mut s, &ua, version, &a.replace('1', &version.to_string()));
        assert!(messages(&s, &ub).is_empty());
        assert_eq!(s.compile_counts().0, compiled, "b.jai never loads a.jai");
    }

    // An edit outside a body that runs code, which the kept compile cannot answer for, with a type
    // error.
    replace(
        &mut s,
        &ua,
        6,
        "T :: struct { n: int = \"\"; }\nK :: #run 1;\nmain :: () {}\n",
    );
    assert!(!messages(&s, &ua).is_empty());
    assert_eq!(
        s.compile_counts().0,
        compiled + 1,
        "a.jai's own program does"
    );
}

/// The errors published for `doc` (lints left out).
fn errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_new_buffer_the_program_looks_for_recompiles_it() {
    let main = "#load \"gen.jai\";\nmain :: () { generated(); }\n";
    let dir = project("reuse-new-buffer", &[("main.jai", main)]);
    let mut server = Setup::stdlib().start();
    let main = server.open(dir.join("main.jai").to_str().unwrap(), main);

    assert!(
        !errors(&mut server, &main).is_empty(),
        "gen.jai does not exist yet"
    );
    // A buffer for the file the `#load` asked for, never saved: the program can load it now.
    server.open(
        dir.join("gen.jai").to_str().unwrap(),
        "generated :: () {}\n",
    );
    assert_eq!(errors(&mut server, &main), Vec::<String>::new());
}

#[test]
fn a_buffer_compile_time_code_read_recompiles_the_program() {
    let main = "#import \"Basic\";\n#import \"File\";\nDATA :: #run read_entire_file(\"#DIR/data.txt\");\nmain :: () {\n    #assert DATA == \"one\";\n}\n";
    let dir = project("reuse-run-read", &[("data.txt", "one")]);
    let main = main.replace("#DIR", &jacket_config::slashed(&dir));

    std::fs::write(dir.join("main.jai"), &main).unwrap();
    let mut server = Setup::stdlib().start();
    let main = server.open(dir.join("main.jai").to_str().unwrap(), &main);
    let mut data = server.open(dir.join("data.txt").to_str().unwrap(), "one");

    assert_eq!(errors(&mut server, &main), Vec::<String>::new());
    server.replace(&mut data, "two");
    let after = errors(&mut server, &main);

    assert!(
        after
            .iter()
            .any(|m| m.contains("#assert") || m.contains("assert")),
        "the edited data.txt must reach the `#run`: {after:?}"
    );
}

#[test]
fn typing_in_a_file_does_not_recheck_a_program_that_only_searched_its_folder() {
    // The missing module makes the compile list the folders it looked in.
    let a = "#import \"missing_module\";\n";
    let dir = project(
        "reuse-folder-search",
        &[
            ("tests/a.jai", a),
            ("main.jai", "#load \"util.jai\";\nmain :: () { util(); }\n"),
            ("util.jai", "util :: () {}\nY :: 1;\n"),
        ],
    );
    let mut s = workspace_session(&dir);
    let util = uri_of(&dir.join("util.jai"));

    s.enable_workspace_diagnostics();
    s.open(util.clone(), 1, "util :: () {}\nY :: 1;\n".into())
        .unwrap();
    settle::index(&s);
    let (compiled, _) = s.compile_counts();

    // A polymorphic struct is never replaced in place, and an edit inside a body compiles
    // nothing.
    for version in 2..5 {
        replace(
            &mut s,
            &util,
            version,
            &format!("util :: () {{}}\nY :: struct (n := {version}) {{}}\n"),
        );
        settle::index(&s);
    }

    // tests/a.jai looked for `helper` in util.jai's folder but never read util.jai.
    assert_eq!(s.compile_counts().0, compiled + 3, "one compile per edit");
}

/// A file system that remembers each path it was asked to canonicalize.
struct Asked {
    inner: SharedFs,
    paths: Lock<Vec<std::path::PathBuf>>,
}

impl jaic::sema::FileSystem for Asked {
    fn read(&self, path: &std::path::Path) -> Option<Vec<u8>> {
        self.inner.read(path)
    }

    fn is_file(&self, path: &std::path::Path) -> bool {
        self.inner.is_file(path)
    }

    fn is_dir(&self, path: &std::path::Path) -> bool {
        self.inner.is_dir(path)
    }

    fn canonical(&self, path: &std::path::Path) -> std::path::PathBuf {
        self.paths.borrow_mut().push(path.to_path_buf());
        self.inner.canonical(path)
    }

    fn canonical_exact(&self, path: &std::path::Path) -> Option<std::path::PathBuf> {
        self.paths.borrow_mut().push(path.to_path_buf());
        self.inner.canonical_exact(path)
    }

    fn list_dir(&self, path: &std::path::Path) -> Vec<(String, bool)> {
        self.inner.list_dir(path)
    }

    fn stamp(&self, path: &std::path::Path) -> Option<u64> {
        self.inner.stamp(path)
    }
}

#[test]
fn a_compile_does_not_ask_the_file_system_again_for_paths_an_earlier_one_resolved() {
    let main = "#import \"Basic\";\nmain :: () { print(\"%\\n\", 1); }\n";
    let dir = project("reuse-canonical", &[("main.jai", main)]);
    let mut env = test_support::lsp::environment();
    let asked = Arc::new(Asked {
        inner: env.fs.clone(),
        paths: Lock::default(),
    });

    env.fs = asked.clone();
    let mut s = Session::new(jai_language_server::Limits::default(), env);
    let um = uri_of(&dir.join("main.jai"));

    s.open(um.clone(), 1, main.into()).unwrap();
    assert!(messages(&s, &um).is_empty());
    let first: std::collections::BTreeSet<_> = asked.paths.take().into_iter().collect();

    assert!(
        first.len() > 20,
        "a program that imports Basic has many files"
    );
    replace(&mut s, &um, 2, &main.replace('1', "2"));
    assert!(messages(&s, &um).is_empty());
    let again: Vec<_> = asked
        .paths
        .take()
        .into_iter()
        .filter(|path| {
            first.contains(path)
                && path.starts_with(test_support::lsp::stdlib())
                && path.extension().is_some_and(|e| e == "jai")
        })
        .collect();

    assert_eq!(again, Vec::<std::path::PathBuf>::new());
}

#[test]
fn a_replaced_compile_is_freed_when_the_server_is_idle() {
    let main = "main :: () {}\nX :: 1;\n";
    let dir = project("reuse-retire", &[("main.jai", main)]);
    let um = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(um.clone(), 1, main.into()).unwrap();
    assert!(messages(&s, &um).is_empty());
    assert_eq!(s.retired_compiles(), 0);
    // A polymorphic struct is never replaced in place, so the program is checked again.
    replace(&mut s, &um, 2, "main :: () {}\nX :: struct (n := 2) {}\n");
    assert!(messages(&s, &um).is_empty());
    assert_eq!(s.retired_compiles(), 1, "the check did not wait to drop it");
    s.background_work();
    assert_eq!(s.retired_compiles(), 0);
    assert_eq!(s.compile_counts().1, 1);
}

#[test]
fn reopening_an_unchanged_document_keeps_its_compile_for_tokens() {
    let text = "#import \"Basic\";\nmain :: () { print(\"a % b\\n\", 1); }\n";
    let dir = project("reuse-reopen", &[("main.jai", text)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = workspace_session(&dir);
    let specifiers = |s: &Session| {
        s.semantic_tokens(&uri)
            .unwrap()
            .into_iter()
            .filter(|t| t.kind == jai_language_server::SemanticTokenKind::FormatSpecifier)
            .count()
    };

    s.open(uri.clone(), 1, text.into()).unwrap();
    s.defer_compiles(true);
    s.diagnostics(&uri).unwrap();
    s.warm_pending();
    assert_eq!(specifiers(&s), 1);
    let compiled = s.compile_counts().0;

    s.close(&uri).unwrap();
    s.open(uri.clone(), 1, text.into()).unwrap();

    assert_eq!(specifiers(&s), 1, "the specifier is coloured at once");
    assert_eq!(s.compile_counts().0, compiled, "no new compile");
    assert!(!s.compile_pending(), "no compile is queued");
}
