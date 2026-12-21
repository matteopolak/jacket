//! `jacket check --target ios` and `--target ios-simulator` type-check for iOS the way
//! `jacket build` builds for it: as `-os ios`. It needs no Xcode, since nothing is linked.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

fn check(root: &Path, args: &[&str]) -> (bool, String) {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let out = Command::new(jacket)
        .arg("check")
        .args(args)
        .current_dir(root)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("DEVELOPER_DIR", "/nonexistent")
        .output()
        .unwrap();

    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn project(name: &str) -> TempDir {
    let root = TempDir::new(name);

    std::fs::write(
        root.join("jacket.toml"),
        "[project]\nentry = [\"main.jai\"]\n",
    )
    .unwrap();
    // Only an iOS program gets past this line.
    std::fs::write(
        root.join("main.jai"),
        "#assert OS == .IOS, \"not an iOS program\";\nmain :: () {}\n",
    )
    .unwrap();
    root
}

#[test]
fn check_maps_both_ios_targets_to_the_ios_os() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));

    let _ = toolchain::paired_jaic(jacket);

    let root = project("ios-check");

    // The host is not iOS, so the program's own assertion fails without the target.
    let (ok, text) = check(&root, &[]);

    assert!(!ok && text.contains("not an iOS program"), "{text}");

    for spelling in [
        &["--target", "ios"][..],
        &["--target=ios"][..],
        &["--target", "ios-simulator"][..],
    ] {
        let (ok, text) = check(&root, spelling);

        assert!(ok, "{spelling:?}: {text}");
    }
}
