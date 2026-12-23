use std::cell::RefCell;
use std::fs;

use test_support::TempDir;

use super::*;

/// The files a bundle must have.
const FILES: [&str; 5] = [
    "jai_wasm.wasm",
    "engine.mjs",
    "jaifmt-playground.jai",
    "examples.json",
    "THIRD_PARTY_RUST.txt",
];

/// A bundle folder with the required files.
fn stage(dir: &Path) {
    fs::create_dir_all(dir).unwrap();

    for name in FILES {
        fs::write(dir.join(name), "{\"examples\":[]}").unwrap();
    }
}

/// A checkout's root: the bundle script is there.
fn checkout_root(root: &Path) -> PathBuf {
    fs::create_dir_all(root.join("tools/browser")).unwrap();
    fs::write(root.join(BUILD_SCRIPT), "").unwrap();

    root.to_path_buf()
}

fn never(_: &Path) -> Result<(), String> {
    panic!("nothing is built")
}

#[test]
fn an_install_uses_the_playground_beside_jacket() {
    let dir = TempDir::new("doc-asset");
    let install = dir.path().join("jacket-linux-x64");

    stage(&install.join("playground"));
    let found = resolve(&Choice::Default, &install, None, &never).unwrap();

    assert_eq!(found, Some(install.join("playground")));
}

#[test]
fn an_install_wins_over_the_checkout_it_was_built_in() {
    let dir = TempDir::new("doc-asset");
    let install = dir.path().join("install");
    let root = checkout_root(&dir.path().join("repo"));

    stage(&install.join("playground"));
    stage(&root.join(CHECKOUT_BUNDLE));
    let found = resolve(&Choice::Default, &install, Some(&root), &never).unwrap();

    assert_eq!(found, Some(install.join("playground")));
}

#[test]
fn missing_files_in_an_install_name_the_path_and_the_ways_on() {
    let dir = TempDir::new("doc-asset");
    let install = dir.path().join("install");

    fs::create_dir_all(&install).unwrap();
    let error = resolve(&Choice::Default, &install, None, &never).unwrap_err();

    assert!(error.contains("not installed"), "{error}");
    assert!(
        error.contains(&install.join("playground").display().to_string()),
        "{error}"
    );
    assert!(error.contains("reinstall jacket"), "{error}");
    assert!(error.contains("--no-playground"), "{error}");

    // A folder that lacks a file is as broken as no folder, and says which file.
    stage(&install.join("playground"));
    fs::remove_file(install.join("playground/engine.mjs")).unwrap();
    let error = resolve(&Choice::Default, &install, None, &never).unwrap_err();

    assert!(error.contains("engine.mjs"), "{error}");
}

#[test]
fn a_build_from_a_checkout_uses_its_bundle() {
    let dir = TempDir::new("doc-asset");
    let root = checkout_root(&dir.path().join("repo"));

    stage(&root.join(CHECKOUT_BUNDLE));
    let found = resolve(&Choice::Default, dir.path(), Some(&root), &never).unwrap();

    assert_eq!(found, Some(root.join(CHECKOUT_BUNDLE)));
}

#[test]
fn a_build_from_a_checkout_makes_the_missing_bundle_there() {
    let dir = TempDir::new("doc-asset");
    let root = checkout_root(&dir.path().join("repo"));
    let built = RefCell::new(Vec::new());
    let found = resolve(&Choice::Default, dir.path(), Some(&root), &|at| {
        built.borrow_mut().push(at.to_path_buf());
        stage(&at.join(CHECKOUT_BUNDLE));
        Ok(())
    })
    .unwrap()
    .unwrap();

    assert_eq!(*built.borrow(), std::slice::from_ref(&root));
    assert!(found.join("engine.mjs").is_file());

    // A build that fails is the error, with nothing else tried.
    let other = checkout_root(&dir.path().join("other"));
    let error = resolve(&Choice::Default, dir.path(), Some(&other), &|_| {
        Err("the build failed".into())
    })
    .unwrap_err();

    assert_eq!(error, "the build failed");
}

#[test]
fn a_source_folder_without_the_script_is_not_a_checkout() {
    let dir = TempDir::new("doc-asset");
    let error = resolve(&Choice::Default, dir.path(), Some(dir.path()), &never).unwrap_err();

    assert!(error.contains("not installed"), "{error}");
}

#[test]
fn the_flags_need_no_lookup() {
    let dir = TempDir::new("doc-asset");

    assert_eq!(
        resolve(&Choice::None, dir.path(), None, &never).unwrap(),
        None
    );
    assert_eq!(
        resolve(&Choice::Given(Path::new("mine")), dir.path(), None, &never).unwrap(),
        Some(PathBuf::from("mine"))
    );
}
