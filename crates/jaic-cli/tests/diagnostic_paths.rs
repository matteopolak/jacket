//! Where a diagnostic names a file: in the project it is relative to the working folder, in a
//! module search folder it is shown from that folder, and elsewhere it is absolute. A pipe gets
//! no link escape codes.
// Ours: new behaviour.
use std::path::Path;
use std::process::Command;

use test_support::TempDir;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

/// A file with a mistake in it, its procedure named by `name`.
fn bad(name: &str) -> String {
    format!("{name} :: missing_name;\n")
}

fn write(root: &Path, path: &str, text: &str) {
    let full = root.join(path);

    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

/// `work/a/b/c/app` is the project and the working folder; `vendor` and `elsewhere.jai` sit
/// at least three levels up from it, so no relative path reaches them. Only the file `broken`
/// names has a mistake, since checking stops at the first.
fn project(broken: &str) -> TempDir {
    let root = TempDir::new("diagnostic-paths");
    let text = |name: &str| {
        if broken == name {
            bad(name)
        } else {
            format!("{name} :: () {{}}\n")
        }
    };

    write(
        &root,
        "work/a/b/c/app/main.jai",
        "#import \"Bad\";\n#load \"local.jai\";\n#load \"../../../../../elsewhere.jai\";\nmain :: () { a := local; b := vendored; c := far; }\n",
    );
    write(&root, "work/a/b/c/app/local.jai", &text("local"));
    write(&root, "vendor/Bad/module.jai", &text("vendored"));
    write(&root, "elsewhere.jai", &text("far"));
    root
}

fn check(root: &Path) -> String {
    let app = root.join("work/a/b/c/app");
    let output = Command::new(JAIC)
        .current_dir(&app)
        .args(["main.jai", "-check", "-import_dir"])
        .arg(root.join("vendor"))
        .env_remove("NO_COLOR")
        .output()
        .unwrap();

    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_module_folder_file_shows_from_the_folder() {
    let root = project("vendored");
    let text = check(&root);

    assert!(text.contains("<vendor>/Bad/module.jai:1:"), "{text}");
    assert!(!text.contains("../../"), "{text}");
    assert!(!text.contains('\x1b'), "{text}");
}

#[test]
fn a_project_file_stays_relative() {
    let text = check(&project("local"));

    assert!(text.starts_with("local.jai:1:"), "{text}");
}

#[test]
fn an_unrelated_file_is_absolute() {
    let root = project("far");
    let text = check(&root);
    let elsewhere = root.join("elsewhere.jai");

    assert!(
        text.contains(&format!("{}:1:", elsewhere.display())),
        "{text}"
    );
}
