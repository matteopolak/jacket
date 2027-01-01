//! A root prelude wrapper must preserve relative loads and editor navigation.
use std::path::Path;

use test_support::TempDir;
use test_support::lsp::modules_environment;
use test_support::lsp::server::{Expect::*, Setup};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();

    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();

        let kind = entry.file_type().unwrap();

        if kind.is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        } else if kind.is_file() {
            // A FIFO or socket would make the copy wait for a writer that never comes.
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn root_prelude_preserves_diagnostics_hover_and_definition() {
    if jacket_config::env::PRELUDE_TEST_CHILD.os().is_some() {
        let root = std::path::PathBuf::from(jacket_config::env::STDLIB.os().unwrap());
        let text = "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n";
        let main = root.parent().unwrap().join("main.jai");

        std::fs::write(&main, text).unwrap();
        let mut server = Setup::environment(modules_environment(None))
            .workspace_at(root.parent().unwrap())
            .start();
        let doc = server.open(main.to_str().unwrap(), text);
        let errors: Vec<_> = server
            .diagnostics(&doc)
            .into_iter()
            .filter(|d| d.code == "check")
            .collect();

        assert!(errors.is_empty(), "{errors:?}");
        server.hover(&doc, "p|rint").check(&[Has("print")]);

        let definitions = server.definition(&doc, "p|rint");

        assert!(!definitions.is_empty());
        assert!(
            definitions
                .iter()
                .all(|d| d.uri.ends_with("/stdlib/Basic/scalar.jai")),
            "{definitions:?}"
        );
        let completion_path = root.parent().unwrap().join("completion.jai");
        let completion = server.open(completion_path.to_str().unwrap(), "main :: () { Ba }");

        server.completion(&completion, "Ba|").check(&[], &["Base"]);

        return;
    }

    let dir = TempDir::new("jai-prelude-lsp");
    let stdlib = dir.join("stdlib");

    copy_tree(&test_support::lsp::stdlib(), &stdlib);
    std::fs::rename(stdlib.join("prelude"), stdlib.join("core")).unwrap();
    std::fs::write(stdlib.join("Base.jai"), "#load \"core/module.jai\";\n").unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "prelude_entry::root_prelude_preserves_diagnostics_hover_and_definition",
            "--nocapture",
        ])
        .env("JAIC_PRELUDE_TEST_CHILD", "1")
        .env("JAIC_STDLIB", &stdlib)
        .env("JAIC_PRELUDE", "Base.jai")
        .status()
        .unwrap();

    assert!(status.success());
}

#[cfg(unix)]
#[test]
fn copying_a_tree_skips_a_fifo_instead_of_waiting_on_it() {
    let dir = TempDir::new("jai-copy-tree-fifo");
    let from = dir.join("from");

    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(from.join("kept.txt"), "kept").unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(from.join("pipe"))
            .status()
            .unwrap()
            .success()
    );
    let to = dir.join("to");
    let target = to.clone();
    let (done, finished) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        copy_tree(&from, &target);
        let _ = done.send(());
    });

    assert!(
        finished
            .recv_timeout(std::time::Duration::from_secs(30))
            .is_ok(),
        "copy_tree is waiting on the FIFO"
    );
    assert!(to.join("kept.txt").is_file() && !to.join("pipe").exists());
}
