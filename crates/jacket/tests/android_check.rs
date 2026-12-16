//! `jacket check --target android` type-checks for Android the way `jacket build --target android`
//! builds for it: as `-os android`. It needs no NDK or SDK, since nothing is linked.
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
        .env_remove("ANDROID_NDK_HOME")
        .env_remove("ANDROID_NDK_ROOT")
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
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
    // Only an Android program gets past this line.
    std::fs::write(
        root.join("main.jai"),
        "#assert OS == .ANDROID, \"not an Android program\";\nmain :: () {}\n",
    )
    .unwrap();
    root
}

#[test]
fn check_maps_the_android_target_to_the_android_os() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));

    if toolchain::jaic_beside(jacket).is_none() {
        return;
    }

    let root = project("android-check");

    // The host is not Android, so the program's own assertion fails without the target.
    let (ok, text) = check(&root, &[]);

    assert!(!ok && text.contains("not an Android program"), "{text}");

    for spelling in [&["--target", "android"][..], &["--target=android"][..]] {
        let (ok, text) = check(&root, spelling);

        assert!(ok, "{spelling:?}: {text}");
    }
}
