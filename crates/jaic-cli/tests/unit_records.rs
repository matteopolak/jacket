//! `export_unit` writes the same records under every `JAIC_*_SCRAMBLE` seed
//! ([module cache](../../../docs/compiler/module-cache.md#step-a-writing-and-loading-a-unit)).
//! The records name things symbolically, so the order types, procedures and symbols were
//! numbered in cannot show in them.
use std::path::PathBuf;

use test_support::determinism::assert_stable;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn records(unit: &str) -> String {
    let entry = root()
        .join("tests/fixtures/unit-cache")
        .join(unit)
        .join("module.jai");
    let output = assert_stable(
        &PathBuf::from(env!("CARGO_BIN_EXE_jaic")),
        &entry,
        &["-dev_unit_records"],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_small_unit_exports_the_same_records_under_every_seed() {
    let text = records("small");

    for expected in [
        "name: \"LIMIT\"",
        "name: \"Point\"",
        "name: \"twice\"",
        "name: \"add\"",
        "Failed(",
        "Template(",
        "nested_types",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }

    assert!(!text.contains("TypeId"), "{text}");
}

#[test]
fn a_unit_with_a_value_that_cannot_be_written_is_marked_unserializable() {
    let entry = root().join("tests/fixtures/unit-cache/unserializable/module.jai");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
        .args(["-dev_unit_records"])
        .arg(&entry)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("Unserializable"), "{stderr}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("rerun unserializable"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
