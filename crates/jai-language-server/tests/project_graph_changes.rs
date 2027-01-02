//! The program a file belongs to follows changes to the project's graph: `#load` lines added or
//! removed, files created, deleted or renamed on disk, a changed `jacket.toml`, and several
//! workspace folders. Each case compares against what a fresh session says.
use std::path::Path;

use serde_json::json;
use test_support::lsp::project;
use test_support::lsp::server::{Doc, FileChange, Server, Setup};
use test_support::tmp::TempDir;

/// A server whose workspace is `folder`, with `name` of it open.
/// A server on `folder` for a client that asks for diagnostics itself, which has them checked
/// then: nothing the server publishes in its idle time stands in for that check.
fn pulling(folder: &Path) -> Server {
    Setup::stdlib()
        .capabilities(json!({ "textDocument": { "diagnostic": {} } }))
        .workspace_at(folder)
        .start()
}

fn opened(folder: &Path, name: &str) -> (Server, Doc) {
    let mut server = pulling(folder);
    let doc = server.open_disk(name);

    (server, doc)
}

fn check_errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .pull_diagnostics(doc)
        .into_iter()
        // Not the hints published at the places a note points to.
        .filter(|d| d.code == "check" && d.severity != 4)
        .map(|d| d.message)
        .collect()
}

/// Rewrite a file on disk and tell the server, as a client's file watcher would.
fn rewrite(server: &mut Server, folder: &TempDir, name: &str, text: &str) {
    let path = folder.join(name);
    let change = if path.exists() {
        FileChange::Changed
    } else {
        FileChange::Created
    };

    std::fs::write(path, text).unwrap();
    server.file_changed(name, change);
}

fn remove(server: &mut Server, folder: &TempDir, name: &str) {
    std::fs::remove_file(folder.join(name)).unwrap();
    server.file_changed(name, FileChange::Deleted);
}

const MAIN: &str = "#import \"Basic\";\n#load \"a.jai\";\nmain :: () { use_it(); }\n";
const A: &str = "use_it :: () { x := helper(); print(\"%\\n\", x); }\n";
const B: &str = "helper :: () -> int { return 1; }\n";

#[test]
fn a_load_added_on_disk_gives_the_fragment_its_new_siblings() {
    let dir = project(
        "disk-add-load",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let (mut server, a) = opened(dir.path(), "a.jai");

    assert_ne!(
        check_errors(&mut server, &a),
        Vec::<String>::new(),
        "helper is unknown"
    );
    rewrite(
        &mut server,
        &dir,
        "main.jai",
        &MAIN.replace("#load \"a.jai\";", "#load \"a.jai\";\n#load \"b.jai\";"),
    );
    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
}

#[test]
fn a_load_removed_on_disk_takes_the_siblings_away() {
    let main = "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";
    let dir = project(
        "disk-remove-load",
        &[("main.jai", main), ("a.jai", A), ("b.jai", B)],
    );
    let (mut server, a) = opened(dir.path(), "a.jai");

    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
    rewrite(&mut server, &dir, "main.jai", MAIN);
    assert_ne!(check_errors(&mut server, &a), Vec::<String>::new());
}

#[test]
fn a_loaded_file_created_later_joins_the_program() {
    let main = "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";
    let dir = project("create-loaded", &[("main.jai", main), ("a.jai", A)]);
    let (mut server, a) = opened(dir.path(), "a.jai");

    assert_ne!(check_errors(&mut server, &a), Vec::<String>::new());
    rewrite(&mut server, &dir, "b.jai", B);
    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
}

#[test]
fn a_loaded_file_deleted_leaves_the_program() {
    let main = "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";
    let dir = project(
        "delete-loaded",
        &[("main.jai", main), ("a.jai", A), ("b.jai", B)],
    );
    let (mut server, a) = opened(dir.path(), "a.jai");

    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
    remove(&mut server, &dir, "b.jai");
    assert_ne!(check_errors(&mut server, &a), Vec::<String>::new());
}

#[test]
fn a_renamed_loaded_file_follows_the_load_line() {
    let main = "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";
    let dir = project(
        "rename-loaded",
        &[("main.jai", main), ("a.jai", A), ("b.jai", B)],
    );
    let (mut server, a) = opened(dir.path(), "a.jai");

    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
    // Rename `b.jai` to `c.jai`, then fix the load.
    remove(&mut server, &dir, "b.jai");
    rewrite(&mut server, &dir, "c.jai", B);
    assert_ne!(
        check_errors(&mut server, &a),
        Vec::<String>::new(),
        "b.jai is gone"
    );
    rewrite(
        &mut server,
        &dir,
        "main.jai",
        &main.replace("b.jai", "c.jai"),
    );
    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
}

#[test]
fn a_changed_entry_in_jacket_toml_moves_the_fragments_program() {
    let first = "#import \"Basic\";\n#load \"a.jai\";\nmain :: () { use_it(); }\n";
    let second =
        "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";
    let dir = project(
        "toml-entry",
        &[
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
            ("first.jai", first),
            ("second.jai", second),
            ("a.jai", A),
            ("b.jai", B),
        ],
    );
    let (mut server, a) = opened(dir.path(), "a.jai");

    assert_ne!(
        check_errors(&mut server, &a),
        Vec::<String>::new(),
        "first.jai has no helper"
    );
    rewrite(
        &mut server,
        &dir,
        "jacket.toml",
        "[project]\nentry = [\"second.jai\"]\n",
    );
    assert_eq!(check_errors(&mut server, &a), Vec::<String>::new());
}

#[test]
fn each_workspace_folder_keeps_its_own_entries() {
    let one = project(
        "root-one",
        &[("main.jai", MAIN), ("a.jai", A), ("b.jai", B)],
    );
    let other_main =
        "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\nmain :: () { use_it(); }\n";
    let two = project(
        "root-two",
        &[("main.jai", other_main), ("a.jai", A), ("b.jai", B)],
    );
    let mut server = pulling(one.path());

    // Added folders are named relative to the first; an absolute path stays as it is.
    server.change_folders(&[two.path().to_str().unwrap()], &[]);

    for (folder, clean) in [(&one, false), (&two, true)] {
        let path = folder.join("a.jai");
        let text = std::fs::read_to_string(&path).unwrap();
        let a = server.open(path.to_str().unwrap(), &text);
        let errors = check_errors(&mut server, &a);

        assert_eq!(errors.is_empty(), clean, "{}: {errors:?}", folder.display());
    }
}

/// The warning about a `#load`ed file that nothing can read depends on the disk, so creating
/// or deleting the file must leave the same diagnostics a fresh session gives.
#[test]
fn a_loaded_file_created_or_deleted_gives_what_a_fresh_session_gives() {
    let main = "#import \"Basic\";\n#load \"gone.jai\";\nmain :: () {}\n";
    let dir = project(
        "load-warning",
        &[("main.jai", main), ("gone.jai", "gone :: () {}\n")],
    );
    let (mut server, doc) = opened(dir.path(), "main.jai");
    let fresh = || {
        let (mut server, doc) = opened(dir.path(), "main.jai");

        server.pull_diagnostics(&doc)
    };

    assert_eq!(server.pull_diagnostics(&doc), fresh());
    remove(&mut server, &dir, "gone.jai");
    assert!(!fresh().is_empty(), "the `#load` is reported");
    assert_eq!(server.pull_diagnostics(&doc), fresh());
    rewrite(&mut server, &dir, "gone.jai", "gone :: () {}\n");
    assert_eq!(server.pull_diagnostics(&doc), fresh());
}

#[test]
fn opening_a_loader_after_its_target_was_deleted_gives_what_a_fresh_session_gives() {
    let main = "#import \"Basic\";\n#load \"gone.jai\";\nmain :: () {}\n";
    let dir = project(
        "load-warning-open",
        &[
            ("main.jai", main),
            ("gone.jai", "gone :: () {}\n"),
            ("other.jai", "o :: () {}\n"),
        ],
    );
    let (mut server, other) = opened(dir.path(), "other.jai");
    let _ = server.pull_diagnostics(&other);

    remove(&mut server, &dir, "gone.jai");
    let opened_after = server.open("main.jai", main);
    let (mut fresh, fresh_doc) = opened(dir.path(), "main.jai");

    assert!(
        !fresh.pull_diagnostics(&fresh_doc).is_empty(),
        "the `#load` is reported"
    );
    assert_eq!(
        server.pull_diagnostics(&opened_after),
        fresh.pull_diagnostics(&fresh_doc)
    );
}
