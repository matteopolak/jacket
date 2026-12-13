//! Source that compile-time code adds, and when the metaprogram is told about it.
use std::{path::PathBuf, process::Command};

use test_support::process::success_with_stdout as success;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/build-strings")
        .join(name)
}

/// A global that a macro declares with `add_build_string` from a body is visible to the
/// procedures that use it, whichever is checked first.
#[test]
fn a_global_added_from_a_body_is_visible_to_the_other_bodies() {
    success(
        Command::new(env!("CARGO_BIN_EXE_jaic"))
            .arg(fixture("global-from-macro.jai"))
            .arg("-interp")
            .output()
            .unwrap(),
        "0\n5\n",
    );
}
