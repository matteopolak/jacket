//! Lowering procedure bodies stays within an allocation budget. The empty program still lowers
//! the standard library bodies it reaches at compile time, so it measures the shared cost.
use std::process::Command;

use test_support::TempDir;

/// Blocks allocated lowering bodies while checking `source`, from `-timings`.
fn body_allocations(source: &str) -> u64 {
    let dir = TempDir::new("body-allocations");
    let file = dir.join("main.jai");

    std::fs::write(&file, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(&file)
        .args([
            "-check",
            "-serial_parse",
            "-threads",
            "1",
            "-timings_raw",
            "-no_color",
        ])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("jaic-alloc: bodies "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|blocks| blocks.parse().ok())
        .unwrap_or_else(|| panic!("no bodies allocation line in {stderr}"))
}

#[test]
fn the_empty_program_lowers_its_bodies_within_budget() {
    let blocks = body_allocations("main :: () {}\n");

    println!("bodies: {blocks} blocks");
    // About 59 000 today; the budget leaves room for ordinary growth, not for a lost fix.
    assert!(blocks < 70_000, "lowering bodies took {blocks} blocks");
}
