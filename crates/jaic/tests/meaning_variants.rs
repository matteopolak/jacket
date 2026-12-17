//! The files `unused_parameter` reads to find a procedure's variants.
//! Ours: how the `unused_parameter` rule finds a procedure's variants
use jaic::meaning::rules::unused_parameter::load_variants;

#[test]
fn only_the_files_asked_for_are_read() {
    let root = test_support::TempDir::new("unused-parameter-variants");
    let dir = root.join("program");

    std::fs::create_dir(&dir).unwrap();
    let named = dir.join("named.jai");
    let beside = dir.join("beside.jai");

    std::fs::write(&named, "f :: (a: int) {}\n").unwrap();
    std::fs::write(&beside, "f :: (a: int) {}\n").unwrap();

    let found: Vec<_> = load_variants(std::slice::from_ref(&named))
        .into_iter()
        .map(|(path, _)| path)
        .collect();

    assert_eq!(found, [named]);
}
