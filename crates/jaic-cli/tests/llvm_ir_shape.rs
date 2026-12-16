//! The LLVM IR `jaic` hands the optimizer and code generator stays small and cheap to read:
//! each case pins a shape that once made LLVM do avoidable work.
use std::process::Command;

use test_support::TempDir;
use test_support::ir::body;

const SOURCE: &str = r#"
#import "Basic";
Pair :: struct { a, b: s64; }
load_through :: (p: *s64) -> s64 { return p.*; }
store_through :: (p: *Pair, v: s64) { p.b = v; }
two_reads :: (p: *Pair, flag: bool) -> s64 {
    x := p.a;
    if flag return p.b + x;
    return x;
}
main :: () {
    x := 5;
    pair: Pair;
    assert(load_through(*x) == 5);
    store_through(*pair, 3);
    assert(pair.b == 3);
    assert(two_reads(*pair, true) == 3);
}
"#;

fn emit_ir(opt: &str) -> String {
    let dir = TempDir::new("llvm-ir-shape");

    std::fs::write(dir.join("main.jai"), SOURCE).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .args([
            "main.jai",
            opt,
            "-emit_ir",
            "main.ll",
            "-codegen_units",
            "1",
        ])
        .args(["-exe", "main"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(dir.join("main.ll")).unwrap()
}

fn named<'a>(ir: &'a str, name: &str) -> &'a str {
    let define = ir
        .lines()
        .find(|line| line.starts_with("define ") && line.contains(&format!("@{name}.")))
        .unwrap_or_else(|| panic!("no function {name}:\n{ir}"));
    let at = define.find('@').unwrap();
    let end = define[at..].find('(').unwrap() + at;

    body(ir, &define[at + 1..end])
}

/// Every block that an unconditional branch alone leads to is part of that branch's block.
/// Separate blocks cost the instruction selector a DAG each and an unoptimised build keeps
/// them. The allocas block of a function is the one exception: it holds the slots and branches
/// to the first block.
#[test]
fn a_block_reached_only_by_a_jump_is_not_a_block_of_its_own() {
    for opt in ["-O0", "-O2"] {
        let ir = emit_ir(opt);
        let mut merged = Vec::new();

        for function in ir.split("\ndefine ").skip(1) {
            let function = function.split("\n}").next().unwrap();
            let name = function.lines().next().unwrap();
            let mut predecessors = std::collections::BTreeMap::<&str, usize>::new();
            let mut jumps = Vec::new();
            let mut current = "";

            for line in function.lines().skip(1) {
                if let Some(label) = line.strip_suffix(':').or_else(|| {
                    line.split_once(':')
                        .filter(|(label, _)| !label.contains(' ') && !label.starts_with(' '))
                        .map(|(label, _)| label)
                }) {
                    current = label;
                    continue;
                }

                let line = line.split(", !dbg").next().unwrap().trim();

                if let Some(target) = line.strip_prefix("br label %") {
                    *predecessors.entry(target).or_default() += 1;

                    if current != "allocas" {
                        jumps.push((current, target));
                    }
                } else if line.starts_with("br i1 ") || line.starts_with("switch ") {
                    for target in line.split("label %").skip(1) {
                        let target = target.split([',', ' ', ']']).next().unwrap();

                        *predecessors.entry(target).or_default() += 1;
                    }
                }
            }

            for (from, to) in jumps {
                if predecessors[to] == 1 && from != to {
                    merged.push(format!("{name}: {from} -> {to}"));
                }
            }
        }

        assert!(
            merged.is_empty(),
            "{opt}: {} jumps lead to a block with no other way in, such as:\n{}",
            merged.len(),
            merged[..merged.len().min(8)].join("\n")
        );
    }
}

/// A block that only the block lowered just before it leads to starts with what that block
/// proved: the second read of `p` needs no second null check.
#[test]
fn a_pointer_checked_in_the_block_before_is_not_checked_again() {
    for opt in ["-O0", "-O2"] {
        let ir = emit_ir(opt);
        let text = named(&ir, "two_reads");
        let checks = text.matches("@jaic.null_fail(").count();

        assert_eq!(checks, 1, "{opt}: one check expected:\n{text}");
    }
}
