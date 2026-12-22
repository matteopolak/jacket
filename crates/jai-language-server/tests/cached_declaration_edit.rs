//! A library file opened after its module was taken from the unit cache: the compile holds its
//! declarations as stubs, and an edit of one answers as a fresh session does.
use std::path::Path;

use jai_language_server::{DeclarationFallback, Limits, Session, TextChange};
use test_support::TempDir;
use test_support::lsp::{environment_at, position, stdlib, uri_of};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();

    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();

        if kind.is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn change(s: &mut Session, path: &Path, version: i32, text: &str) {
    s.change(
        &uri_of(path),
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

/// What a session says about the program and the library file.
fn answers(s: &Session, main: &Path, text: &str, module: &Path) -> String {
    let at = position(text, text.find("RED").unwrap());

    format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n",
        s.diagnostics(&uri_of(main)),
        s.diagnostics(&uri_of(module)),
        s.hover(&uri_of(main), at),
        s.definition(&uri_of(main), at),
    )
}

#[test]
fn an_edit_of_a_stubbed_using_enum_answers_as_a_fresh_session() {
    edits_answer_as_fresh(
        "using Colour :: enum { RED; GREEN; }\n",
        "#import \"Basic\";\n#import \"Tinted\";\n\
         main :: () {\n    a := RED;\n    b := Colour.GREEN;\n    print(\"% %\\n\", a, b);\n}\n",
        &[
            ("using Colour :: enum { RED; BLUE; }\n", false),
            ("using Colour :: enum u8 { RED; GREEN; }\n", false),
            ("using Colour :: enum { GREEN; }\n", false),
            ("Colour :: 3;\n", false),
            ("\n", false),
        ],
    );
}

#[test]
fn an_edit_of_a_stubbed_enum_answers_as_a_fresh_session() {
    edits_answer_as_fresh(
        "Colour :: enum { RED; GREEN; }\n",
        "#import \"Basic\";\n#import \"Tinted\";\n\
         main :: () {\n    a := Colour.RED;\n    b := Colour.GREEN;\n    print(\"% %\\n\", a, b);\n}\n",
        &[
            ("Colour :: enum { RED; BLUE; }\n", false),
            ("Colour :: struct { RED: int; }\n", false),
            ("Colour :: 3;\n", true),
            ("Colour :: () {}\n", true),
            ("\n", true),
        ],
    );
}

/// Each of `changes` to the library module, made in a session that took the module from the
/// unit cache, against a fresh session on the changed text. A comment below the declaration
/// stays, so only the declaration is edited. A change that says so takes a type away, which is
/// not done in the kept compile: a stub is a type there as it is when it was parsed.
fn edits_answer_as_fresh(module_text: &str, main_text: &str, changes: &[(&str, bool)]) {
    let dir = TempDir::new("jailsp-cached-declaration-edit");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = dir.join("stdlib");
    let module = library.join("Tinted/module.jai");
    let project = dir.join("project");
    let main = project.join("main.jai");
    let main_after = format!("{main_text}other :: () {{}}\n");

    copy_tree(&stdlib(), &library);
    std::fs::create_dir_all(library.join("Tinted")).unwrap();
    std::fs::create_dir_all(&project).unwrap();

    let session = || {
        let mut s = Session::new(Limits::default(), environment_at(library.clone(), None));

        s.set_workspace_folders(vec![project.clone()]);
        s
    };

    let commented = format!("{module_text}// a\n");

    for &(changed, takes_a_type) in changes {
        let changed = format!("{changed}// a\n");

        std::fs::write(&module, &commented).unwrap();
        std::fs::write(&main, main_text).unwrap();

        let mut edited = session();

        // The first compile reads the library and keeps it; the second takes it from there.
        edited.open(uri_of(&main), 1, main_text.into()).unwrap();
        edited.diagnostics(&uri_of(&main)).unwrap();
        change(&mut edited, &main, 2, &main_after);
        edited.diagnostics(&uri_of(&main)).unwrap();
        edited.open(uri_of(&module), 1, commented.clone()).unwrap();
        edited.diagnostics(&uri_of(&module)).unwrap();

        // The first edit of a file may compile its program again; the next is made in the
        // kept compile when it can be.
        change(&mut edited, &module, 2, &format!("{commented}// b\n"));
        edited.diagnostics(&uri_of(&module)).unwrap();
        change(&mut edited, &module, 3, &changed);

        let got = answers(&edited, &main, &main_after, &module);

        assert!(
            !takes_a_type
                || edited
                    .compile_work()
                    .fallbacks
                    .count(DeclarationFallback::Type)
                    == 1,
            "{changed:?} was made in the kept compile"
        );

        std::fs::write(&module, &changed).unwrap();
        std::fs::write(&main, &main_after).unwrap();

        let mut fresh = session();

        fresh.open(uri_of(&main), 1, main_after.clone()).unwrap();
        fresh.open(uri_of(&module), 1, changed.clone()).unwrap();

        assert_eq!(
            got,
            answers(&fresh, &main, &main_after, &module),
            "{changed:?}"
        );
    }
}
