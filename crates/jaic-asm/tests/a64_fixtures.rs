//! Ours: every `a64::Emit` method, replayed from `fixtures/a64.txt`, writes the bytes `llvm-mc` assembles
//! and prints the text `Text` is specified to print.
//!
//! The fixture is made by `tools/generators/asm_fixtures_a64.py`; `--check` fails when it is stale.
mod a64_common;

use a64_common::{METHODS, encode, hex, method_of, print, unhex};

const FIXTURE: &str = include_str!("fixtures/a64.txt");

/// `(call, bytes, text)` of each row.
fn rows() -> Vec<(&'static str, &'static str, &'static str)> {
    FIXTURE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (head, text) = l.split_once(" | ").expect("a text column");
            let (call, bytes) = head.split_once(" = ").expect("a bytes column");

            (call, bytes, text)
        })
        .collect()
}

#[test]
fn every_row_encodes_to_the_assembler_bytes() {
    let mut failures = Vec::new();

    for (call, bytes, _) in rows() {
        let ours = encode(call);

        if ours != unhex(bytes) {
            failures.push(format!("{call}: expected {bytes}, got {}", hex(&ours)));
        }
    }

    assert!(
        failures.is_empty(),
        "{}",
        failures[..failures.len().min(20)].join("\n")
    );
}

#[test]
fn every_row_prints_the_specified_text() {
    let mut failures = Vec::new();

    for (call, _, text) in rows() {
        let ours = print(call);

        if ours != text {
            failures.push(format!("{call}: expected {text:?}, got {ours:?}"));
        }
    }

    assert!(
        failures.is_empty(),
        "{}",
        failures[..failures.len().min(20)].join("\n")
    );
}

/// Methods with no operand to vary, or three: the rows they can have.
fn needed(method: &str) -> usize {
    match method {
        "ret" | "yield_" | "isb" | "nop" => 1,
        "dmb" => 3,
        _ => 20,
    }
}

#[test]
fn every_method_has_enough_rows() {
    let rows = rows();

    for method in METHODS {
        let n = rows
            .iter()
            .filter(|(c, ..)| method_of(c) == *method)
            .count();

        assert!(n >= needed(method), "{method} has {n} rows");
    }

    for (call, ..) in &rows {
        assert!(
            METHODS.contains(&method_of(call)),
            "{call} is not a known method"
        );
    }
}
