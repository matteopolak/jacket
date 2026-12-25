//! These tests share the integration suite's gate: jaic must be built beside jacket.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::{TempDir, toolchain};

fn tools() -> Option<PathBuf> {
    let jacket = PathBuf::from(env!("CARGO_BIN_EXE_jacket"));

    let _ = toolchain::paired_jaic(&jacket);

    Some(jacket)
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const SHAPES: &str =
    "/// A point on the plane.\nPoint :: struct {\n    x: float;\n    y: float;\n}\n";

const DRAW: &str = "Shapes :: #import \"Shapes\";\n\n/// Moves `p` to the origin.\nreset :: (p: Shapes.Point) -> Shapes.Point {\n    return .{};\n}\n";

/// `jacket doc lib --check --emit-input input`, then every module page it wrote.
fn pages(jacket: &Path, temp: &TempDir, extra: &[&str]) -> String {
    let output = Command::new(jacket)
        .args(["doc", "lib", "--check", "--emit-input"])
        .arg(temp.join("input"))
        .args(extra)
        .env("JAIC_STDLIB", repo().join("stdlib"))
        .env("XDG_CACHE_HOME", temp.join("cache"))
        .env("LOCALAPPDATA", temp.join("cache"))
        .current_dir(temp)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(output.status.success(), "{said}");
    let mut pages = String::new();

    for entry in std::fs::read_dir(temp.join("input/modules")).unwrap() {
        pages += &std::fs::read_to_string(entry.unwrap().path()).unwrap();
    }

    pages
}

#[test]
fn a_type_of_another_module_of_the_library_links() {
    let Some(jacket) = tools() else {
        return;
    };
    let temp = TempDir::new("doc-import-dir-sibling");

    temp.write("lib/Shapes/module.jai", SHAPES);
    temp.write("lib/Draw/module.jai", DRAW);
    let pages = pages(&jacket, &temp, &[]);

    assert!(
        pages.contains("/api/Shapes/Point"),
        "no link to Point in {pages}"
    );
}

#[test]
fn flags_after_the_dashes_add_import_directories() {
    let Some(jacket) = tools() else {
        return;
    };
    let temp = TempDir::new("doc-import-dir-flag");

    temp.write(
        "vendor/Shapes/module.jai",
        "/// Makes a point.\nmake :: () {}\n",
    );
    temp.write(
        "lib/Draw/module.jai",
        "Shapes :: #import \"Shapes\";\n\nmake :: Shapes.make;\n",
    );
    // `Draw.make` takes the docs of the `Shapes` module that only the flag lets it find.
    assert!(!pages(&jacket, &temp, &[]).contains("Makes a point."));
    let pages = pages(&jacket, &temp, &["--", "-import_dir", "vendor"]);

    assert!(pages.contains("Makes a point."), "{pages}");
}

/// A type of a generated module has no page, which is an error only for a name nothing declares.
#[test]
fn a_type_of_a_built_binding_is_known() {
    let Some(jacket) = tools() else {
        return;
    };
    let temp = TempDir::new("doc-import-dir-binding");

    temp.write(
        "built/Extensions/Bindings/Shapes/module.jai",
        "Point :: struct {\n    x: float;\n}\n",
    );
    temp.write(
        "lib/Draw/module.jai",
        "using Bindings :: #import \"Extensions/Bindings/Shapes\";\n\n/// The point at `x`.\nat :: (x: float) -> Point {\n    return .{x};\n}\n",
    );
    let pages = pages(&jacket, &temp, &["--", "-bindings_dir", "linux-x64=built"]);

    assert!(pages.contains("The point at"), "{pages}");
}

#[test]
fn an_exported_library_constant_has_no_type_named_for_its_modifier() {
    let Some(jacket) = tools() else {
        return;
    };
    let temp = TempDir::new("doc-library-constant");

    // `system` is also a documented procedure of the module, and the word after the comma of
    // `#library,system`, which is not a name.
    temp.write(
        "lib/Native/module.jai",
        "/// Runs a command.\nsystem :: (command: string) -> s32 {\n    return 0;\n}\n\n/// The native library.\nnative :: #library,system \"native\";\n",
    );
    let pages = pages(&jacket, &temp, &[]);

    assert!(
        pages.contains("#library,system"),
        "the signature of the constant is missing in {pages}"
    );
    assert!(
        !pages.contains("#library,<a"),
        "the modifier `system` links to the procedure of that name in {pages}"
    );
}

/// Runs git in `dir`, as somebody with no settings of their own.
fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();

    assert!(output.status.success(), "{args:?}: {output:?}");
}

#[test]
fn source_links_name_files_by_their_place_in_the_repository() {
    let Some(jacket) = tools() else {
        return;
    };
    let temp = TempDir::new("doc-source-links");

    temp.write("lib/Shapes/module.jai", SHAPES);
    temp.write(
        "lib/Passed/module.jai",
        "using Bindings :: #import \"Extensions/Bindings/Made\";\n",
    );
    temp.write(
        "built/Extensions/Bindings/Made/module.jai",
        "// A made one.\nMADE :: 1;\n",
    );
    temp.write(
        "built/Extensions/Bindings/Elsewhere/module.jai",
        "OTHER :: 1;\n",
    );
    git(&temp, &["init", "-q"]);
    git(&temp, &["add", "lib", "built"]);
    git(&temp, &["commit", "-q", "-m", "a"]);
    // A file that differs from the commit has no lines to link to there.
    temp.write("lib/Shapes/more.jai", "\n");
    temp.write(
        "lib/Edited/module.jai",
        "/// Not in the commit.\nEDITED :: 1;\n",
    );
    let pages = pages(
        &jacket,
        &temp,
        &[
            "--repo",
            "https://example.com/r",
            "--",
            "-import_dir",
            "built",
        ],
    );
    let links: std::collections::BTreeSet<&str> = pages
        .split("https://example.com/r/blob/")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap().split_once('/').unwrap().1)
        .collect();

    assert!(links.contains("lib/Shapes/module.jai#L2"), "{links:?}");
    assert!(
        links.contains("built/Extensions/Bindings/Made/module.jai#L2"),
        "{links:?}"
    );
    assert!(
        links
            .iter()
            .all(|l| l.starts_with("lib/") || l.starts_with("built/")),
        "{links:?}"
    );
    assert!(!links.iter().any(|l| l.contains("Edited")), "{links:?}");
}
