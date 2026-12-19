//! The `jaic` command of the compiler's integration tests, with the flags the test harness asks of
//! every build.
//!
//! - `JACKET_TEST_CODEGEN_UNITS=N` (the CI sweep that divides every native build into parts,
//!   docs/maintainers/native/llvm-backend.md) adds `-codegen_units N -backend llvm`, since only
//!   LLVM divides a build.
//! - Otherwise `JACKET_TEST_BACKEND=NAME` adds `-backend NAME`, so the whole suite can run with one
//!   code generator. `jaic` itself never reads the variable.
//!
//! The flags come first: a test that pins its own count or backend passes the flag again later,
//! and the last one wins. A test of the build `jaic` chooses when nothing names a backend starts
//! [`jaic_unflagged`] instead.
//!
//! ```ignore
//! let output = test_support::jaic!().args(["main.jai", "-exe", "main"]).output().unwrap();
//! ```
use std::ffi::{OsStr, OsString};
use std::process::Command;

use jacket_config::env::{TEST_BACKEND, TEST_CODEGEN_UNITS};

/// The `jaic` of the calling test crate (`CARGO_BIN_EXE_jaic`), started by [`jaic`](crate::command::jaic).
#[macro_export]
macro_rules! jaic {
    () => {
        $crate::command::jaic(env!("CARGO_BIN_EXE_jaic"))
    };
}

/// `jaic` at `exe`, with the harness's flags (see the module).
pub fn jaic(exe: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(exe);

    command.args(harness_flags(
        TEST_CODEGEN_UNITS.os().as_deref(),
        TEST_BACKEND.os().as_deref(),
    ));
    command
}

/// `jaic` at `exe` without the harness's flags: for a test of the build `jaic` chooses itself.
pub fn jaic_unflagged(exe: impl AsRef<OsStr>) -> Command {
    Command::new(exe)
}

/// The flags `jaic` starts with when `JACKET_TEST_CODEGEN_UNITS` is `units` and
/// `JACKET_TEST_BACKEND` is `backend`.
pub fn harness_flags(units: Option<&OsStr>, backend: Option<&OsStr>) -> Vec<OsString> {
    match (units, backend) {
        (Some(units), _) => vec![
            "-codegen_units".into(),
            units.to_os_string(),
            "-backend".into(),
            "llvm".into(),
        ],
        (None, Some(backend)) => vec!["-backend".into(), backend.to_os_string()],
        (None, None) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(units: Option<&str>, backend: Option<&str>) -> Vec<OsString> {
        harness_flags(units.map(OsStr::new), backend.map(OsStr::new))
    }

    #[test]
    fn nothing_set_adds_no_flags() {
        assert!(flags(None, None).is_empty());
    }

    #[test]
    fn the_backend_comes_before_the_tests_own_flags() {
        assert_eq!(flags(None, Some("direct")), ["-backend", "direct"]);
    }

    #[test]
    fn codegen_units_pin_llvm_over_the_backend() {
        let expected = ["-codegen_units", "4", "-backend", "llvm"];

        assert_eq!(flags(Some("4"), None), expected);
        assert_eq!(flags(Some("4"), Some("direct")), expected);
    }

    #[test]
    fn an_unflagged_jaic_ignores_the_harness() {
        assert_eq!(jaic_unflagged("jaic").get_args().count(), 0);
    }
}
