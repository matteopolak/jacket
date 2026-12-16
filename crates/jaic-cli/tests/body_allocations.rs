//! Lowering procedure bodies stays within an allocation budget. The empty program still lowers
//! the standard library bodies it reaches at compile time, so it measures the shared cost.
use std::process::Command;

use test_support::TempDir;

/// Blocks allocated in the phase `phase` (`bodies` or `total`) while checking `source`, from
/// `-timings_raw`.
fn allocations(source: &str, phase: &str) -> u64 {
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
        .find_map(|line| line.strip_prefix(&format!("jaic-alloc: {phase} ")))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|blocks| blocks.parse().ok())
        .unwrap_or_else(|| panic!("no {phase} allocation line in {stderr}"))
}

#[test]
fn the_empty_program_lowers_its_bodies_within_budget() {
    let blocks = allocations("main :: () {}\n", "bodies");

    println!("bodies: {blocks} blocks");
    // About 59 000 today; the budget leaves room for ordinary growth, not for a lost fix.
    assert!(blocks < 70_000, "lowering bodies took {blocks} blocks");
}

#[test]
fn the_empty_program_checks_within_budget() {
    let blocks = allocations("main :: () {}\n", "total");

    println!("total: {blocks} blocks");
    // About 271 000 today, and 455 000 on Windows, whose standard library loads the Windows
    // declarations. The standard library's `offset_of` calls are thousands, so a cost added to
    // each one (recording where its names are written for an editor) showed up in every compile
    // as 20 000 blocks.
    let budget = if cfg!(windows) {
        470_000
    } else {
        285_000
    };

    assert!(blocks < budget, "checking took {blocks} blocks");
}

/// `jaic-alloc: units` counts what declaring the files of modules requested: some, and a part of
/// the front end's.
#[test]
fn declaring_units_is_counted_as_part_of_the_front_end() {
    let units = allocations("#import \"Basic\";\nmain :: () {}\n", "units");
    let front_end = allocations("#import \"Basic\";\nmain :: () {}\n", "front end");

    println!("units: {units} blocks of {front_end}");
    assert!(units > 1_000, "{units} blocks for the units");
    assert!(units < front_end, "{units} of {front_end} blocks");
}
