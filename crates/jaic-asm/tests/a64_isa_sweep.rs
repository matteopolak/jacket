//! Every encoding of the `jaic-isa` arm64 table with random operands: `encode` against the
//! bytes `llvm-mc` gives for `text`. Needs LLVM, so it is `#[ignore]`d:
//! `cargo test -p jaic-asm --test a64_isa_sweep -- --include-ignored`.
#![allow(
    clippy::disallowed_methods,
    reason = "the bytes are arm64's own, little-endian"
)]
mod a64_isa_cases;

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use a64_isa_cases::{Rng, case};
use jaic_asm::a64::table::{Insn, encode, text};
use jaic_isa::a64::instructions;

fn run(tool: &str, args: &[&str]) {
    let tool = jacket_config::llvm::tool(tool).unwrap_or_else(|e| panic!("{e}"));
    let out = Command::new(&tool)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{} did not start: {e}", tool.display()));

    assert!(
        out.status.success(),
        "{} failed:\n{}",
        tool.display(),
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .take(60)
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
#[ignore = "runs llvm-mc over every encoding; run with --include-ignored"]
fn every_encoding_is_what_llvm_mc_assembles() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("a64_isa_sweep");

    std::fs::create_dir_all(&dir).unwrap();

    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut ours = Vec::new();
    let mut source = String::new();
    let mut names = Vec::new();

    for instruction in instructions() {
        for enc in instruction.encodings {
            for size in enc.sizes.iter() {
                for round in 0..8 {
                    let operands = case(&mut rng, instruction, enc, size, round);
                    let insn = Insn {
                        instruction,
                        enc,
                        operands: &operands,
                        size,
                    };
                    let word = encode(&insn).unwrap_or_else(|| {
                        panic!("{} does not encode {operands:?} {size:?}", instruction.name)
                    });
                    let line = text(&insn);

                    writeln!(source, "{line}").unwrap();
                    ours.push(word);
                    names.push(line);
                }
            }
        }
    }

    let [asm, object, binary] = ["cases.s", "cases.o", "cases.bin"].map(|n| {
        dir.join(n)
            .to_str()
            .expect("a UTF-8 target directory")
            .to_owned()
    });

    std::fs::write(&asm, source).unwrap();
    run(
        "llvm-mc",
        &[
            "-filetype=obj",
            "-triple=aarch64-unknown-linux-gnu",
            "-mattr=+all",
            "-o",
            &object,
            &asm,
        ],
    );
    run(
        "llvm-objcopy",
        &["-O", "binary", "--only-section=.text", &object, &binary],
    );

    let theirs: Vec<u32> = std::fs::read(&binary)
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect();

    assert_eq!(theirs.len(), ours.len(), "one instruction a line");

    let mut wrong = std::collections::BTreeMap::new();

    for ((ours, theirs), line) in ours.iter().zip(&theirs).zip(&names) {
        if ours != theirs {
            let name = line.split(' ').next().unwrap_or_default().to_owned();

            wrong
                .entry(name)
                .or_insert_with(|| format!("{line}: {ours:08x}, not {theirs:08x}"));
        }
    }

    assert!(
        wrong.is_empty(),
        "{} mnemonics differ:\n{}",
        wrong.len(),
        wrong
            .values()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    println!("{} cases agree", ours.len());
}
