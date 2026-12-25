//! `jacket clean --user-cache` removes what the tools wrote in the cache folders, and nothing
//! else of a folder the environment names.

use std::path::Path;
use std::process::Command;

use test_support::TempDir;

#[test]
fn a_named_cache_folder_keeps_what_jacket_did_not_write() {
    let dir = TempDir::new("jacket-clean-user-cache");
    let ours = [
        "jaic/crash-runtime/1/lib",
        "jaic/jailsp/index",
        "jaic/build-stamps",
        "jaic/.build-stamps-12",
        "deps/1.deps",
        "deps/1.listing",
        "deps/.1.listing.12.0.tmp",
        "cache/jacket/test-deps/1.deps",
    ];
    let theirs = [
        "jaic/notes.txt",
        "jaic/src/main.jai",
        "deps/main.jai",
        "deps/src/2.deps",
    ];

    for path in ours.iter().chain(&theirs) {
        dir.write(path, "x");
    }

    let status = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["clean", "--user-cache"])
        .current_dir(dir.path())
        .env("JAIC_CACHE_DIR", dir.join("jaic"))
        .env("JACKET_TEST_DEPS_DIR", dir.join("deps"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LOCALAPPDATA", dir.join("cache"))
        .status()
        .unwrap();

    assert!(status.success());
    let left = |paths: &[&str]| -> Vec<String> {
        paths
            .iter()
            .filter(|path| Path::new(&dir.join(path)).exists())
            .map(ToString::to_string)
            .collect()
    };

    assert_eq!(left(&theirs), theirs);
    assert_eq!(left(&ours), Vec::<String>::new());
}
