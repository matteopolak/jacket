//! `s128`, `u128`, `float128` and `float16` in built programs (`tests/compiler/semantics/wide-scalars.jai`):
//! the host build runs and agrees with the folded constants, and a Windows cross build links,
//! as its toolchain has none of the 128-bit routines and `Runtime_Support`'s are used instead.
use std::path::Path;
use std::process::Command;

use test_support::TempDir;

use super::{jaic, repo_root};

/// A program that loads the fixture and exits with `check()`.
pub(super) fn wide_scalars_program(dir: &Path) -> std::path::PathBuf {
    let fixture = repo_root().join("tests/compiler/semantics/wide-scalars.jai");
    let program = dir.join("wide.jai");

    std::fs::write(
        &program,
        format!(
            "#load \"{}\";\n#import \"Basic\";\nmain :: () {{ exit(check()); }}\n",
            jacket_config::slashed(&fixture)
        ),
    )
    .unwrap();
    program
}

#[test]
fn wide_scalars_run_natively() {
    let dir = TempDir::new("native-wide-scalars");
    let program = wide_scalars_program(&dir);

    for flag in ["-O0", "-O2"] {
        let exe = dir.join(format!("wide{flag}"));
        let build = jaic()
            .arg(&program)
            .arg(flag)
            .arg("-exe")
            .arg(&exe)
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{flag}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            run.status.code(),
            Some(0),
            "{flag}: check() names the first mismatch"
        );
    }
}

#[test]
fn wide_scalars_link_for_windows() {
    let dir = TempDir::new("native-wide-scalars-windows");
    let program = wide_scalars_program(&dir);

    for (cpu, toolchain) in [
        ("x64", "x86_64-w64-mingw32-gcc"),
        ("arm64", "aarch64-w64-mingw32-clang"),
    ] {
        if cfg!(windows) || Command::new(toolchain).arg("--version").output().is_err() {
            continue;
        }

        let build = jaic()
            .arg(&program)
            .args(["-os", "windows", "-cpu", cpu, "-exe"])
            .arg(dir.join(format!("wide-{cpu}")))
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{cpu}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
    }
}
