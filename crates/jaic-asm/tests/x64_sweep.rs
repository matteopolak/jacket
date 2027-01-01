//! Ours: 20,000 random x86-64 calls, written by `Asm` and disassembled by `llvm-objdump`, say what
//! the generator's assembly text for the same call says when `llvm-mc` assembles it. Calls that need
//! no relocation or label: those are in the fixtures.
//!
//! Needs `python3`, `llvm-mc` and `llvm-objdump`, so it is `#[ignore]`d:
//! `cargo test -p jaic-asm --test x64_sweep -- --ignored`.
mod x64_ops;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic_asm::Code;
use jaic_asm::x64::Asm;
use x64_ops::{llvm, run};

const CASES: usize = 10_000;
const SEEDS: [u64; 2] = [20_260_101, 7];

fn tool(name: &str, args: &[&str], input: Option<&str>) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let mut cmd = Command::new(llvm(name));

    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().expect("spawn an llvm tool");
    let mut stdin = child.stdin.take().unwrap();
    let input = input.unwrap_or_default().to_string();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let out = child.wait_with_output().unwrap();

    writer.join().unwrap();
    assert!(
        out.status.success(),
        "{name} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The instructions of an assembly file, per symbol, as `llvm-objdump` disassembles the object.
fn disassemble(dir: &Path, name: &str, asm: &str) -> Vec<(String, Vec<String>)> {
    let obj = dir.join(format!("{name}.o"));
    let obj = obj.to_str().unwrap();

    tool(
        "llvm-mc",
        &[
            "-filetype=obj",
            "-triple=x86_64-unknown-linux-gnu",
            "-o",
            obj,
        ],
        Some(asm),
    );

    let mut out: Vec<(String, Vec<String>)> = Vec::new();

    for line in tool("llvm-objdump", &["-d", "--no-show-raw-insn", obj], None).lines() {
        if let Some(rest) = line.strip_suffix(">:") {
            if let Some((_, name)) = rest.split_once('<') {
                out.push((name.to_string(), Vec::new()));
            }
        } else if let (Some((_, insn)), Some(last)) = (line.split_once(":\t"), out.last_mut()) {
            last.1
                .push(insn.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }

    out
}

/// `CASES` calls of random operands and the assembly text for each, from the fixture generator.
fn random_rows(seed: u64) -> String {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/generators/asm_fixtures.py");
    let out = Command::new("python3")
        .arg(script)
        .args(["--sweep", &CASES.to_string(), &seed.to_string()])
        .output()
        .expect("python3 runs");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("the generator writes text")
}

fn sweep(seed: u64) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("x64_sweep_{seed}"));

    std::fs::create_dir_all(&dir).unwrap();

    let mut calls = Vec::new();
    let mut ours = String::new();
    let mut theirs = String::new();

    for (i, row) in random_rows(seed).lines().enumerate() {
        let (call, text) = row.split_once(" | ").expect("a text column");
        let mut a = Asm::new();

        run(&mut a, call);

        let bytes = a.product().bytes;
        let _ = writeln!(ours, "row{i}:");

        if !bytes.is_empty() {
            let bytes: Vec<String> = bytes.iter().map(ToString::to_string).collect();
            let _ = writeln!(ours, "\t.byte {}", bytes.join(","));
        }

        let _ = writeln!(theirs, "row{i}:\n\t{}", text.replace("\\n", "\n\t"));

        calls.push(call.to_string());
    }

    assert_eq!(calls.len(), CASES);

    let ours = disassemble(&dir, "ours", &ours);
    let theirs = disassemble(&dir, "theirs", &theirs);

    assert_eq!(ours.len(), theirs.len(), "symbol counts differ");

    let bad: Vec<String> = ours
        .iter()
        .zip(&theirs)
        .filter(|(a, b)| a != b)
        .map(|(a, b)| format!("{}: ours {:?}, assembler {:?}", a.0, a.1, b.1))
        .collect();

    assert!(
        bad.is_empty(),
        "seed {seed}: {} calls differ:\n{}",
        bad.len(),
        bad[..bad.len().min(30)].join("\n")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "runs python3, llvm-mc and llvm-objdump over 20,000 random calls; run with --ignored"]
fn random_calls_disassemble_like_the_assembler_output() {
    for seed in SEEDS {
        sweep(seed);
    }
}
