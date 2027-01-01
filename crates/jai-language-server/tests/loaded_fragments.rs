//! A file another module `#load`s is analysed as part of that module, so it sees the names the
//! module declares or imports, even when the loader lives in another folder.
use test_support::TempDir;
use test_support::lsp::project;
use test_support::lsp::server::{Doc, Expect::Is, Server, Setup};

/// The messages of the type errors published for `doc`.
fn check_errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect()
}

/// A server on `folder` with `file` of it open.
fn open_file(folder: &TempDir, file: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().workspace_at(folder.path()).start();
    let doc = server.open_disk(file);

    (server, doc)
}

const FRAGMENT: &str = "total :: () -> int {\n    p: Point;\n    p.x = LIMIT;\n    \
                        print(\"%\\n\", p.x);\n    return p.x;\n}\n";

fn tree(extra: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    let mut files = vec![
        (
            "Shapes/module.jai",
            "#import \"Basic\";\nPoint :: struct { x: int; y: int; }\nLIMIT :: 7;\n\
             #load \"../internal/fragment.jai\";\n"
                .to_string(),
        ),
        ("internal/fragment.jai", FRAGMENT.to_string()),
    ];

    files.extend(extra.iter().map(|(p, t)| (*p, t.to_string())));
    files
}

fn make(name: &str, files: &[(&str, String)]) -> TempDir {
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    project(name, &borrowed)
}

#[test]
fn fragment_sees_its_loaders_struct_constant_and_imports() {
    let folder = make("names", &tree(&[]));
    let (mut server, fragment) = open_file(&folder, "internal/fragment.jai");

    assert_eq!(
        check_errors(&mut server, &fragment),
        Vec::<String>::new(),
        "{FRAGMENT}"
    );
    server
        .hover(&fragment, "= |LIMIT")
        .check(&[Is("#scope_export LIMIT : s64 : 7")]);
}

#[test]
fn fragment_loaded_by_several_modules_gets_the_same_owner_each_time() {
    // `Zeta` loads the fragment too but declares nothing; `Shapes` sorts first among equals.
    let folder = make(
        "several",
        &tree(&[("Zeta/module.jai", "#load \"../internal/fragment.jai\";\n")]),
    );

    for _ in 0..2 {
        let (mut server, fragment) = open_file(&folder, "internal/fragment.jai");

        assert_eq!(
            check_errors(&mut server, &fragment),
            Vec::<String>::new(),
            "{FRAGMENT}"
        );
    }
}

#[test]
fn module_root_keeps_being_its_own_program() {
    let folder = make("root", &tree(&[]));
    let (mut server, module) = open_file(&folder, "Shapes/module.jai");

    assert_eq!(
        check_errors(&mut server, &module),
        Vec::<String>::new(),
        "{}",
        module.text()
    );
}

#[test]
fn editing_a_loaders_loads_moves_the_fragments_owner() {
    let folder = make("edited-loads", &tree(&[]));
    let (mut server, fragment) = open_file(&folder, "internal/fragment.jai");

    assert_eq!(
        check_errors(&mut server, &fragment),
        Vec::<String>::new(),
        "{FRAGMENT}"
    );
    let mut module = server.open_disk("Shapes/module.jai");
    let text = module.text().to_owned();

    // Edits that leave the `#load`s alone keep the owner.
    server.replace(&mut module, &format!("// edited\n{text}"));
    assert_eq!(
        check_errors(&mut server, &fragment),
        Vec::<String>::new(),
        "{}",
        module.text()
    );
    // Without its `#load`, `Shapes` no longer owns the fragment, which cannot see `LIMIT`.
    server.replace(&mut module, &text.replace("#load", "// #load"));
    assert_ne!(
        check_errors(&mut server, &fragment),
        [] as [std::string::String; 0],
        "{}",
        module.text()
    );
    server.replace(&mut module, &text);
    assert_eq!(
        check_errors(&mut server, &fragment),
        Vec::<String>::new(),
        "{}",
        module.text()
    );
}
