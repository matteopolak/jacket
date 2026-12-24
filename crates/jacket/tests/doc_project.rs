//! `jacket doc` with no path documents the project it runs in, and the standard library outside
//! one or with `--stdlib`.
use std::path::Path;
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

/// `jacket doc --check` in `dir`, writing the view model to `dir/input`.
fn doc(dir: &Path, args: &[&str]) -> Output {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);

    Command::new(jacket)
        .args([
            "doc",
            "--check",
            "--no-test-examples",
            "--allow-broken-links",
        ])
        .args(["--emit-input", "input"])
        .args(args)
        .current_dir(dir)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The ids of the modules the view model has pages for.
fn modules(dir: &Path) -> String {
    std::fs::read_dir(dir.join("input/modules"))
        .expect("the view model")
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect()
}

#[test]
fn a_project_without_a_doc_path_documents_itself() {
    let temp = TempDir::new("doc-project");

    temp.write(
        "shapes/jacket.toml",
        "[project]\nentry = [\"module.jai\"]\n",
    );
    temp.write("shapes/module.jai", "/// A point.\nPoint :: struct {}\n");
    temp.write("shapes/inner/note.txt", "");

    for dir in ["shapes", "shapes/inner"] {
        let out = doc(&temp.join(dir), &[]);

        assert!(out.status.success(), "{}", said(&out));
        let pages = modules(&temp.join(dir));

        assert!(pages.contains("Point"), "{pages}");
        assert!(!pages.contains("print_to_builder"), "{pages}");
    }
}

#[test]
fn a_project_with_no_module_says_how_to_document_the_standard_library() {
    let temp = TempDir::new("doc-project-program");

    temp.write("jacket.toml", "[project]\nentry = [\"main.jai\"]\n");
    temp.write("main.jai", "main :: () {}\n");
    let out = doc(&temp, &[]);

    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("no modules in"), "{}", said(&out));
    assert!(said(&out).contains("jacket doc --stdlib"), "{}", said(&out));

    let out = doc(&temp, &["--stdlib", "--module", "String"]);

    assert!(out.status.success(), "{}", said(&out));
    assert!(modules(&temp).contains("String"));
}
