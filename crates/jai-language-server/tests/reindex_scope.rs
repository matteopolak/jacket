//! What an edit or a save invalidates: saving a stdlib file the editor has open, or rewriting one
//! with its text, compiles nothing again; an edit in one program leaves the others checked.
use std::path::Path;
use std::sync::Arc;

use jai_language_server::{DocumentUri, Session, TextChange};
use test_support::lsp::{session_over, uri_of};
use test_support::tmp::TempDir;

const MODULE: &str = "shared :: () -> int { return 1; }\n";
const PROGRAMS: [&str; 4] = ["a.jai", "b.jai", "c.jai", "d.jai"];

fn program(name: &str) -> String {
    format!("#import \"Shared\";\nmain :: () {{ x := shared(); }}\n// {name}\n")
}

/// Four programs importing the stdlib module `Shared`: `(project, stdlib, session)`.
fn workspace(name: &str) -> (TempDir, TempDir, Session) {
    let project = TempDir::new(&format!("jailsp-{name}-project"));
    let stdlib = TempDir::new(&format!("jailsp-{name}-stdlib"));

    for file in PROGRAMS {
        project.write_all(&[(file, &program(file))]);
    }

    stdlib.write_all(&[("Shared/module.jai", MODULE)]);
    let mut s = session_over(
        Arc::new(jaic::sema::NativeFs),
        &[stdlib.path().to_str().unwrap()],
        None,
    );

    s.set_workspace_folders(vec![project.path().to_path_buf()]);
    (project, stdlib, s)
}

/// Runs the idle indexing to the end.
fn index(s: &Session) {
    for _ in 0..200 {
        if !s.indexing_pending() {
            return;
        }

        s.index_workspace();
    }

    panic!("indexing does not finish");
}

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

fn saved(s: &mut Session, path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    s.saved_file_changed(path, false);
}

#[test]
fn saving_an_open_stdlib_file_compiles_nothing_again() {
    let (project, stdlib, mut s) = workspace("stdlib-save-open");
    let module = stdlib.path().join("Shared/module.jai");
    let (a, shared) = (uri_of(&project.path().join("a.jai")), uri_of(&module));

    s.open(a.clone(), 1, program("a.jai")).unwrap();
    s.open(shared.clone(), 1, MODULE.into()).unwrap();
    index(&s);
    let edited = "shared :: () -> int { return 2; }\n";

    replace(&mut s, &shared, 2, edited);
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, edited);
    index(&s);
    assert_eq!(s.compile_counts().0, compiles, "the buffer was compiled");
    assert!(s.diagnostics(&a).is_ok());
}

#[test]
fn rewriting_a_closed_stdlib_file_with_its_text_compiles_nothing_again() {
    let (project, stdlib, mut s) = workspace("stdlib-save-same");
    let module = stdlib.path().join("Shared/module.jai");

    s.open(uri_of(&project.path().join("a.jai")), 1, program("a.jai"))
        .unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, MODULE);
    index(&s);
    assert_eq!(s.compile_counts().0, compiles);
}

#[test]
fn an_edit_in_one_program_compiles_only_that_program_again() {
    let (project, _stdlib, mut s) = workspace("edit-one-program");
    let a = uri_of(&project.path().join("a.jai"));

    s.open(a.clone(), 1, program("a.jai")).unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();

    replace(
        &mut s,
        &a,
        2,
        "#import \"Shared\";\nmain :: () { x : int = \"\"; }\n",
    );
    index(&s);
    assert!(s.diagnostics(&a).is_ok());
    assert_eq!(s.compile_counts().0, compiles + 1, "only a.jai's program");
}

#[test]
fn rewriting_a_closed_stdlib_file_with_new_text_compiles_its_programs_again() {
    let (project, stdlib, mut s) = workspace("stdlib-save-new");
    let module = stdlib.path().join("Shared/module.jai");

    s.open(uri_of(&project.path().join("a.jai")), 1, program("a.jai"))
        .unwrap();
    index(&s);
    let (compiles, _) = s.compile_counts();

    saved(&mut s, &module, "shared :: () -> int { return 3; }\n");
    index(&s);
    assert!(s.compile_counts().0 > compiles);
}
