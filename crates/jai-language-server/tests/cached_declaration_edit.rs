//! A library file opened after its module was taken from the unit cache: the compile holds its
//! declarations as stubs, and an edit of one answers as a fresh session does.
use std::path::{Path, PathBuf};

use test_support::TempDir;
use test_support::lsp::server::{Doc, Server, Setup};
use test_support::lsp::{environment_at, position, stdlib};

pub(crate) fn copy_tree(from: &Path, to: &Path) {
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


/// A copy of the stdlib with the module `Tinted` added, and an empty project beside it.
pub(crate) struct Library {
    pub(crate) _dir: TempDir,
    pub(crate) root: PathBuf,
    pub(crate) project: PathBuf,
    pub(crate) module: PathBuf,
    pub(crate) main: PathBuf,
}

impl Library {
    pub(crate) fn new() -> Self {
        let dir = TempDir::new("jailsp-cached-declaration-edit");
        let canonical = std::fs::canonicalize(dir.path()).unwrap();
        let root = canonical.join("stdlib");
        let module = root.join("Tinted/module.jai");
        let project = canonical.join("project");
        let main = project.join("main.jai");

        copy_tree(&stdlib(), &root);
        std::fs::create_dir_all(root.join("Tinted")).unwrap();
        std::fs::create_dir_all(&project).unwrap();

        Self {
            _dir: dir,
            root,
            project,
            module,
            main,
        }
    }
}

/// Each of `changes` to the library module, made in a server that took the module from the
/// unit cache, against a fresh server on the changed text. A comment below the declaration
/// stays, so only the declaration is edited.
fn edits_through_the_protocol_answer_as_fresh(
    module_text: &str,
    main_text: &str,
    changes: &[&str],
) {
    let library = Library::new();
    let (main, module) = (
        library.main.to_str().unwrap(),
        library.module.to_str().unwrap(),
    );
    let main_after = format!("{main_text}other :: () {{}}\n");
    let at = position(&main_after, main_after.find("RED").unwrap());
    let start = || {
        Setup::environment(environment_at(library.root.clone(), None))
            .workspace_at(&library.project)
            .start()
    };
    let answers = |server: &mut Server, main_doc: &Doc, module_doc: &Doc| {
        format!(
            "{:?}\n{:?}\n{:?}\n{:?}\n",
            server.diagnostics(main_doc),
            server.diagnostics(module_doc),
            server.try_hover(main_doc, at),
            server.definition(main_doc, at),
        )
    };
    let commented = format!("{module_text}// a\n");

    for &changed in changes {
        let changed = format!("{changed}// a\n");

        std::fs::write(&library.module, &commented).unwrap();
        std::fs::write(&library.main, main_text).unwrap();

        let mut edited = start();

        // The first compile reads the library and keeps it; the second takes it from there.
        let mut main_doc = edited.open(main, main_text);

        edited.diagnostics(&main_doc);
        edited.replace(&mut main_doc, &main_after);
        edited.diagnostics(&main_doc);

        let mut module_doc = edited.open(module, &commented);

        edited.diagnostics(&module_doc);

        // The first edit of a file may compile its program again; the next is made in the
        // kept compile when it can be.
        edited.replace(&mut module_doc, &format!("{commented}// b\n"));
        edited.diagnostics(&module_doc);

        // A compile took the modules from the unit cache, so the kept one holds stubs.
        let logs = edited.take_logs();

        assert!(logs.iter().any(|l| l.contains(" hit, 0 built")), "{logs:?}");
        let work = |server: &mut Server| {
            let stats = server
                .try_query("jai/stats", &main_doc, at, serde_json::json!({}))
                .unwrap();

            (
                stats["declarations"].as_u64(),
                stats["declarationFallbacks"]["notADeclaration"]
                    .as_u64()
                    .unwrap_or(0),
            )
        };
        let (replaced, refused) = work(&mut edited);

        edited.replace(&mut module_doc, &changed);

        let got = answers(&mut edited, &main_doc, &module_doc);
        let (replaced_after, refused_after) = work(&mut edited);

        // A `using` declares names beside its own, so its edit is not made in the kept
        // compile: the program is checked again.
        assert_eq!(replaced_after, replaced, "{changed:?}");
        assert!(refused_after > refused, "{changed:?}");

        std::fs::write(&library.module, &changed).unwrap();
        std::fs::write(&library.main, &main_after).unwrap();

        let mut fresh = start();
        let main_doc = fresh.open(main, &main_after);
        let module_doc = fresh.open(module, &changed);

        assert_eq!(
            got,
            answers(&mut fresh, &main_doc, &module_doc),
            "{changed:?}"
        );
    }
}


#[test]
fn an_edit_of_a_stubbed_using_enum_answers_as_a_fresh_session() {
    edits_through_the_protocol_answer_as_fresh(
        "using Colour :: enum { RED; GREEN; }\n",
        "#import \"Basic\";\n#import \"Tinted\";\n\
         main :: () {\n    a := RED;\n    b := Colour.GREEN;\n    print(\"% %\\n\", a, b);\n}\n",
        &[
            "using Colour :: enum { RED; BLUE; }\n",
            "using Colour :: enum u8 { RED; GREEN; }\n",
            "using Colour :: enum { GREEN; }\n",
            "Colour :: 3;\n",
            "\n",
        ],
    );
}
