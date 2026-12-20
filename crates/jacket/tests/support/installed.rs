use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

pub(crate) fn stdlib() -> PathBuf {
    test_support::repo::stdlib()
}

/// A scratch directory of its own, so tests do not share files.
pub(crate) fn scratch(name: &str) -> TempDir {
    let dir = TempDir::new(&format!("jacket-test-{name}"));

    std::fs::create_dir_all(&dir).expect("create the scratch directory");
    dir
}

/// `jacket` and `jaic` copied into a fresh directory, as an unpacked archive has them. `jaic`
/// is built first when this test run has not built it.
pub(crate) fn archive(root: &Path) -> PathBuf {
    let suffix = std::env::consts::EXE_SUFFIX;
    let jaic = test_support::toolchain::built_jaic();

    let bin = root.join("archive");

    std::fs::create_dir_all(&bin).expect("create the archive directory");
    std::fs::copy(&jaic, bin.join(format!("jaic{suffix}"))).expect("copy jaic");
    let jacket = bin.join(format!("jacket{suffix}"));

    std::fs::copy(env!("CARGO_BIN_EXE_jacket"), &jacket).expect("copy jacket");
    jacket
}

pub(crate) fn jacket(exe: &Path, dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(exe)
        .args(args)
        .current_dir(dir)
        .env("JAIC_STDLIB", stdlib())
        .output()
        .expect("start jacket")
}
