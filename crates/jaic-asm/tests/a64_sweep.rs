//! Ours: 10,000 random arm64 calls, written by `Asm` and disassembled by `llvm-objdump`, say what the same call's
//! assembly text says when `llvm-mc` assembles it; and the fixture is not stale.
//!
//! These need `python3`, `llvm-mc`, `llvm-objcopy` and `llvm-objdump`, so they are `#[ignore]`d:
//! `cargo test -p jaic-asm --test a64_sweep -- --ignored`. A missing tool fails them with the install command.
mod a64_common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use a64_common::{encode, print};

const CASES: usize = 10_000;
const SEEDS: [u64; 2] = [20_260_101, 7];
const FEATURES: &str = "-mattr=+neon,+fp-armv8,+sha2,+sha3";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// An LLVM tool from the pinned install; a missing one fails the test with what to install.
fn llvm(name: &str) -> PathBuf {
    jacket_config::llvm::tool(name).unwrap_or_else(|e| panic!("{e}"))
}

fn run(cmd: &mut Command) -> String {
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("{cmd:?} did not start: {e} (install python3 and LLVM 23)"));

    assert!(
        out.status.success(),
        "{cmd:?} failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Disassembles the object `asm` assembles to: per row symbol, the instructions without addresses.
fn disassemble(dir: &Path, name: &str, asm: &str) -> Vec<(String, Vec<String>)> {
    let src = dir.join(format!("{name}.s"));
    let obj = dir.join(format!("{name}.o"));

    std::fs::write(&src, asm).unwrap();
    run(Command::new(llvm("llvm-mc"))
        .args(["-triple=aarch64", FEATURES, "-filetype=obj", "-o"])
        .arg(&obj)
        .arg(&src));
    let text = run(Command::new(llvm("llvm-objdump"))
        .args([
            "-d",
            "--no-show-raw-insn",
            "--triple=aarch64",
            "--mattr=+neon,+fp-armv8,+sha2,+sha3",
        ])
        .arg(&obj));
    let mut out: Vec<(String, Vec<String>)> = Vec::new();

    for line in text.lines() {
        if let Some(rest) = line.strip_suffix(">:") {
            if let Some((_, name)) = rest.split_once('<') {
                out.push((name.to_string(), Vec::new()));
            }
        } else if let (Some((_, insn)), Some(last)) = (line.split_once(":\t"), out.last_mut()) {
            // A branch names its target as an address and a symbol; both are the same on both sides.
            last.1.push(insn.trim().to_string());
        }
    }

    out
}

fn sweep(seed: u64) {
    let dir = std::env::temp_dir().join(format!("jaic-a64-sweep-{}-{seed}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let rows = run(Command::new("python3")
        .arg(root().join("tools/generators/asm_fixtures_a64.py"))
        .args(["--sweep", &CASES.to_string(), &seed.to_string()]));
    let mut ours = String::from(".text\n");
    let mut theirs = String::from(".text\n");
    let mut calls = Vec::new();

    for (i, row) in rows.lines().enumerate() {
        let (call, text) = row.split_once(" | ").expect("a text column");
        let bytes = encode(call);

        assert_eq!(print(call), text, "{call}: Text prints something else");
        let _ = writeln!(ours, "row{i}:");

        for chunk in bytes.chunks(4) {
            let _ = writeln!(
                ours,
                ".byte {}",
                chunk
                    .iter()
                    .map(|b| format!("{b:#04x}"))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }

        let _ = writeln!(theirs, "row{i}:");

        for insn in text.split(" ; ") {
            let _ = writeln!(theirs, "{}", insn.replace(".L0_", &format!(".Lr{i}_")));
        }

        calls.push(call.to_string());
    }

    assert_eq!(calls.len(), CASES);
    let a = disassemble(&dir, "ours", &ours);
    let b = disassemble(&dir, "theirs", &theirs);
    let mut bad = Vec::new();

    assert_eq!(a.len(), b.len());

    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        if x != y {
            bad.push(format!(
                "{}\n  ours:   {:?}\n  llvm-mc: {:?}",
                calls[i], x.1, y.1
            ));
        }
    }

    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        bad.is_empty(),
        "{} of {CASES} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(10)].join("\n")
    );
}

#[test]
#[ignore = "needs python3 and LLVM 23"]
fn random_calls_disassemble_as_the_assemblers_bytes_do() {
    for seed in SEEDS {
        sweep(seed);
    }
}

#[test]
#[ignore = "needs python3 and LLVM 23"]
fn the_fixture_is_not_stale() {
    let out = Command::new("python3")
        .arg(root().join("tools/generators/asm_fixtures_a64.py"))
        .arg("--check")
        .output()
        .unwrap_or_else(|e| panic!("python3 did not start: {e}; install python3 and LLVM 23"));

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
