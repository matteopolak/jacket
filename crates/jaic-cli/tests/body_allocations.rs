//! Lowering procedure bodies stays within an allocation budget. The empty program still lowers
//! the standard library bodies it reaches at compile time, so it measures the shared cost.
use std::process::Command;

use test_support::TempDir;

/// Blocks allocated in the phase `phase` (`bodies` or `total`) while checking `source`, from
/// `-timings_raw`.
fn allocations(source: &str, phase: &str) -> u64 {
    counts(source, phase).0
}

/// Blocks and bytes allocated in the phase `phase` when checking `source`.
fn counts(source: &str, phase: &str) -> (u64, u64) {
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
        .and_then(|rest| {
            let mut counts = rest.split_whitespace().map(|n| n.parse().ok());

            Some((counts.next()??, counts.next()??))
        })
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

/// Naming one overload set many times costs allocations in proportion to the calls, not to the
/// calls times the members: a set of 800 procedures, each called once, took 940 blocks per
/// procedure once the compile kept where each procedure is named.
#[test]
fn calls_to_a_large_overload_set_allocate_in_proportion_to_its_size() {
    const SIZE: usize = 800;

    let mut source = String::new();

    for i in 0..SIZE {
        source.push_str(&format!("Kind_{i} :: struct {{ v: s64; }}\n"));
        source.push_str(&format!(
            "area :: (x: Kind_{i}) -> s64 {{ return x.v + {i}; }}\n"
        ));
    }

    source.push_str("main :: () {\n");

    for i in 0..SIZE {
        source.push_str(&format!("    area(Kind_{i}.{{ v = {i} }});\n"));
    }

    source.push_str("}\n");

    let empty = allocations("main :: () {}\n", "total");
    let blocks = allocations(&source, "total");
    let per_procedure = blocks.saturating_sub(empty) / SIZE as u64;

    println!("{per_procedure} blocks per procedure");
    assert!(
        per_procedure < 400,
        "{per_procedure} blocks per procedure of a set of {SIZE}"
    );
}

/// Rendering a warning reads nothing of the file before it when the output is plain text: a file
/// with a block comment and 400 unused variables took 180 000 bytes for each warning, as each
/// one worked out how many comments were open at its line.
#[test]
fn warnings_in_plain_text_cost_the_same_however_far_into_the_file_they_are() {
    const WARNINGS: u64 = 400;

    let mut source = String::from("/* a comment */\n");

    for i in 0..WARNINGS {
        source.push_str(&format!("f{i} :: () {{\n    unused_{i} := {i};\n}}\n"));
    }

    source.push_str("main :: () {}\n");

    let (_, empty) = counts("main :: () {}\n", "total");
    let (_, bytes) = counts(&source, "total");
    let per_warning = bytes.saturating_sub(empty) / WARNINGS;

    println!("{per_warning} bytes per warning");
    assert!(per_warning < 40_000, "{per_warning} bytes per warning");
}

/// A rule that reads a procedure's body walks its tree without a list for each node: 300
/// statements of a procedure with an unused parameter took 6 700 blocks over the empty program,
/// 2 100 of them lists of children.
#[test]
fn a_rule_walking_a_body_allocates_nothing_for_each_node() {
    let mut source = String::from("f :: (x: s64, unused: s64) -> s64 {\n    a := x;\n");

    for i in 0..300 {
        source.push_str(&format!("    a = a + x * {i} - 1;\n"));
    }

    source.push_str("    return a;\n}\nmain :: () {}\n");

    let empty = allocations("main :: () {}\n", "total");
    let blocks = allocations(&source, "total").saturating_sub(empty);

    println!("{blocks} blocks over the empty program");
    assert!(blocks < 5_500, "{blocks} blocks over the empty program");
}
