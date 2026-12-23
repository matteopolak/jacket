//! `jacket doc` finds the playground in the folder beside the installed `jacket`, so a fresh
//! project needs no setup. These tests share the integration suite's gate: jaic must be built
//! beside jacket. The error for a missing `playground/` is tested where the folder is looked up
//! (`doc::asset`): a binary built here would fall back to this checkout's bundle.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

/// An install layout: `jacket` and `jaic` in one folder, as an archive unpacks them.
fn install(temp: &TempDir) -> PathBuf {
    let jacket = PathBuf::from(env!("CARGO_BIN_EXE_jacket"));
    let jaic = toolchain::paired_jaic(&jacket);
    let dir = temp.join("jacket-linux-x64");

    std::fs::create_dir_all(&dir).unwrap();

    for tool in [&jacket, &jaic] {
        let to = dir.join(tool.file_name().unwrap());

        // A link to the file would make `jacket` find its real folder, not this one.
        if std::fs::hard_link(tool, &to).is_err() {
            test_support::program::copy(tool, &to);
        }
    }

    dir
}

/// The files a playground folder must hold, as one example.
fn stage_playground(dir: &Path) {
    std::fs::create_dir_all(dir.join("hello")).unwrap();
    std::fs::write(dir.join("jai_wasm.wasm"), "\0asm").unwrap();
    std::fs::write(dir.join("engine.mjs"), "// engine").unwrap();
    std::fs::write(dir.join("jaifmt-playground.jai"), "// format").unwrap();
    std::fs::write(dir.join("THIRD_PARTY_RUST.txt"), "notices").unwrap();
    std::fs::write(
        dir.join("examples.json"),
        r#"{"examples":[{"name":"hello","files":["main.jai"],"assets":[]}]}"#,
    )
    .unwrap();
    std::fs::write(dir.join("hello/main.jai"), "main :: () {}").unwrap();
}

/// A fresh one-module library to document.
fn project(temp: &TempDir) -> PathBuf {
    let dir = temp.join("project");

    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("lib/module.jai"),
        "// Says hello.\nhello :: () {}\n",
    )
    .unwrap();

    dir
}

fn document(install: &Path, project: &Path, extra: &[&str]) -> Output {
    Command::new(install.join(format!("jacket{}", std::env::consts::EXE_SUFFIX)))
        .args(["doc", "lib", "--no-test-examples", "--out", "site"])
        .args(extra)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("XDG_CACHE_HOME", project.join("cache"))
        .env("LOCALAPPDATA", project.join("cache"))
        .current_dir(project)
        .output()
        .unwrap()
}

#[test]
fn a_fresh_project_gets_the_playground_from_the_install_with_no_setup() {
    let temp = TempDir::new("doc-playground");
    let install = install(&temp);
    let project = project(&temp);

    stage_playground(&install.join("playground"));
    let output = document(&install, &project, &[]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let site = project.join("site");

    assert!(site.join("runtime/jai_wasm.wasm").is_file());
    assert!(site.join("runtime/hello/main.jai").is_file());
    // The compiler's third-party notices travel with it.
    assert!(site.join("runtime/THIRD_PARTY_RUST.txt").is_file());
    assert!(site.join("runtime.json").is_file());
    let page = std::fs::read_to_string(site.join("playground.html")).unwrap();

    assert!(page.contains("id=\"pg\""), "the playground page is the app");
}

/// A site must not hand out a compiler without the notices of the code in it, a bundle you built
/// included.
#[test]
fn a_bundle_without_the_compilers_notices_is_refused() {
    let temp = TempDir::new("doc-playground");
    let install = install(&temp);
    let project = project(&temp);
    let own = temp.join("own-bundle");

    stage_playground(&own);
    std::fs::remove_file(own.join("THIRD_PARTY_RUST.txt")).unwrap();
    let output = document(&install, &project, &["--runtime", own.to_str().unwrap()]);
    let said = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{said}");
    assert!(said.contains("THIRD_PARTY_RUST.txt"), "{said}");
}

#[test]
fn no_playground_builds_the_site_without_it() {
    let temp = TempDir::new("doc-playground");
    let install = install(&temp);
    let project = project(&temp);
    let output = document(&install, &project, &["--no-playground"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!project.join("site/runtime").exists());
}
