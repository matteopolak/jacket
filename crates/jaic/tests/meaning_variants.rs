//! The files `unused_parameter` reads to find a procedure's variants.
//! Ours: how the `unused_parameter` rule finds a procedure's variants
use std::path::PathBuf;

use jaic::meaning::rules::unused_parameter::load_variants;

#[test]
fn files_the_program_loads_are_not_read_for_variants() {
    // A variant must be in a file the program does not load, so reading the loaded ones
    // (a large program's own siblings, parsed again on every lint) finds nothing it keeps.
    let root = test_support::TempDir::new("unused-parameter-variants");
    let dir = root.join("program");

    std::fs::create_dir(&dir).unwrap();
    let loaded = dir.join("loaded.jai");
    let other = dir.join("other.jai");

    std::fs::write(&loaded, "f :: (a: int) {}\n").unwrap();
    std::fs::write(&other, "f :: (a: int) {}\n").unwrap();

    let found: Vec<PathBuf> = load_variants(&dir, &|p| p == loaded)
        .into_iter()
        .map(|(path, _)| path)
        .collect();

    assert_eq!(found, [other]);
}
