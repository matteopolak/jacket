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
Trio :: struct { a, b, c: s64; }
join_after_both_sides :: (p: *Trio, flag: bool) -> s64 {
    x := p.a;
    y := 0;
    if flag y = p.b; else y = p.c;
    return x + y + p.a;
}
one_side_only :: (p: *Trio, flag: bool) -> s64 {
    y := 0;
    if flag y = p.a;
    return y + p.a;
}
in_a_loop :: (p: *Trio, n: s64) -> s64 {
    sum := 0;
    x := p.a;
    for 0..n-1 { sum += p.b + x; }
    return sum;
}
fields_upward :: (p: *Trio) -> s64 { return p.a + p.b + p.c; }
fields_downward :: (p: *Trio) -> s64 { return p.c + p.b + p.a; }
fields_after_the_first :: (p: *Trio) -> s64 { return p.b + p.c + p.b; }
reassigned :: (p: *Trio, q: *Trio) -> s64 {
    x := p.a;
    p = q;
    return x + p.a;
}
reassigned_in_a_loop :: (p: *Trio, q: *Trio, n: s64) -> s64 {
    sum := 0;
    for 0..n-1 {
        sum += p.a;
        p = q;
    }
    return sum;
}
nested_blocks :: (n: s64) -> s64 {
    total := 0;
    if n > 0 {
        if n > 1 {
            total += n;
        }
        {
            inner := n * 2;
            total += inner;
        }
    }
    return total;
}
local_address :: () -> s64 {
    t := Trio.{a = 1, b = 2, c = 3};
    p := *t;
    return p.a + p.b + p.c;
}
reject :: (ok: bool, name: string, n: s64) {
    assert(ok, "bad % of %", n, name);
}
main :: () {
    x := 5;
    pair: Pair;
    reject(true, "x", 1);
    assert(load_through(*x) == 5);
    store_through(*pair, 3);
    assert(pair.b == 3);
    assert(two_reads(*pair, true) == 3);
    trio := Trio.{a = 1, b = 2, c = 3};
    assert(join_after_both_sides(*trio, true) == 4);
    assert(one_side_only(*trio, true) == 2);
    assert(in_a_loop(*trio, 3) == 9);
    assert(fields_upward(*trio) == 6);
    assert(fields_downward(*trio) == 6);
    assert(fields_after_the_first(*trio) == 7);
    assert(reassigned(*trio, *trio) == 2);
    assert(reassigned_in_a_loop(*trio, *trio, 2) == 2);
    assert(local_address() == 6);
    assert(nested_blocks(2) == 6);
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

/// An assertion's message, argument list and location are looked at only when it fails, so they
/// are built on the failing side of its branch, not for every call that passes.
#[test]
fn an_assertion_builds_its_message_only_where_it_fails() {
    for opt in ["-O0", "-O2"] {
        let ir = emit_ir(opt);
        let text = named(&ir, "reject");
        let mut blocks: Vec<(&str, Vec<&str>)> = Vec::new();

        for line in text.lines() {
            if !line.starts_with(' ') && line.contains(':') {
                blocks.push((line, Vec::new()));
            } else if let Some((_, lines)) = blocks.last_mut() {
                lines.push(line);
            }
        }

        let builds = |lines: &[&str]| lines.iter().any(|l| l.contains("@type_info."));
        let fails = |lines: &[&str]| lines.iter().any(|l| l.contains("@assert_helper."));
        let misplaced: Vec<&str> = blocks
            .iter()
            .filter(|(_, lines)| builds(lines) != fails(lines))
            .map(|(label, _)| *label)
            .collect();

        assert!(
            blocks.iter().any(|(_, lines)| builds(lines)) && misplaced.is_empty(),
            "{opt}: the argument list is built in {misplaced:?}, not in the block that reports:\n{text}"
        );
    }
}

/// How many null checks each function of `SOURCE` keeps, and why: a pointer an earlier access
/// went through is not checked again in a block that follows it, wherever the paths between the
/// two meet or loop, unless some path changed the variable that holds it or the earlier access
/// was at a larger offset.
#[test]
fn a_pointer_that_passed_a_check_is_not_checked_again_where_the_check_dominates() {
    let cases = [
        // A dominating read, then both sides of a branch and the join.
        ("join_after_both_sides", 1),
        // Only one side checked: the join checks again.
        ("one_side_only", 2),
        // The read before the loop covers the loop body, whose back edge changes nothing.
        ("in_a_loop", 1),
        // An access at offset 0 covers later accesses at larger offsets, not the other way round.
        ("fields_upward", 1),
        ("fields_downward", 3),
        ("fields_after_the_first", 1),
        // A store to the variable brings the check back, also along a back edge.
        ("reassigned", 2),
        ("reassigned_in_a_loop", 1),
        // The address of a local is never null.
        ("local_address", 0),
    ];

    for opt in ["-O0", "-O2"] {
        let ir = emit_ir(opt);

        for (name, expected) in cases {
            let text = named(&ir, name);
            let checks = text.matches("@jaic.null_fail(").count();

            assert_eq!(checks, expected, "{opt}: {name}:\n{text}");
        }
    }
}

/// A lexical block in the debug information stands for a scope that declares a variable: a
/// block without one shows a debugger nothing the block around it does not, and costs a scope in
/// every location inside it.
#[test]
fn every_lexical_block_in_the_debug_information_declares_a_variable() {
    for opt in ["-O0", "-O2"] {
        let ir = emit_ir(opt);
        let scopes: Vec<&str> = ir
            .lines()
            .filter_map(|l| {
                let at = l.find("!DILocalVariable(")?;
                let scope = l[at..].split("scope: ").nth(1)?;

                scope.split([',', ')']).next()
            })
            .collect();
        let blocks: Vec<&str> = ir
            .lines()
            .filter(|l| l.contains("= distinct !DILexicalBlock("))
            .filter_map(|l| l.split(" = ").next())
            .collect();

        assert!(!blocks.is_empty(), "{opt}: no lexical blocks to check");

        let empty: Vec<&&str> = blocks.iter().filter(|b| !scopes.contains(b)).collect();

        assert!(
            empty.is_empty(),
            "{opt}: {} of {} lexical blocks declare no variable, such as {:?}",
            empty.len(),
            blocks.len(),
            &empty[..empty.len().min(5)]
        );
    }
}
