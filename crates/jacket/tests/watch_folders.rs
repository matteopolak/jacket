//! `jacket watch` sees edits in every folder the build reads, not the project folder alone.
// Unix only: the stand-in compiler is a shell script, and Windows starts only an `.exe` by the
// name `jaic`.
#![cfg(unix)]
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use test_support::TempDir;

/// How long a build of the stand-in compiler may take to be reported, on a loaded machine.
const PATIENCE: Duration = Duration::from_secs(60);

#[test]
fn an_edit_in_an_import_folder_outside_the_project_builds_again() {
    let root = TempDir::new("watch-folders");

    root.write(
        "app/jacket.toml",
        "[project]\nimport-path = [\"../shared\"]\n",
    );
    root.write("app/main.jai", "main :: () {}\n");
    root.write("shared/Util/module.jai", "one :: 1;\n");
    test_support::program::write(root.join("jaic"), "#!/bin/sh\nexit 0\n");
    test_support::program::copy(env!("CARGO_BIN_EXE_jacket"), root.join("jacket"));

    let mut watch = Command::new(root.join("jacket"))
        .current_dir(root.join("app"))
        .args(["watch"])
        .env("JACKET_NO_UPDATE_CHECK", "1")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let errors = BufReader::new(watch.stderr.take().unwrap());
    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        for line in errors.lines().map_while(Result::ok) {
            if line.contains("waiting for a .jai file") {
                let _ = tx.send(());
            }
        }
    });
    let first = rx.recv_timeout(PATIENCE);

    root.write("shared/Util/module.jai", "one :: 1 + 1;\n");
    let second = rx.recv_timeout(PATIENCE);
    let _ = watch.kill();
    let _ = watch.wait();

    first.expect("the first build");
    second.expect("a build for the edit");
}
