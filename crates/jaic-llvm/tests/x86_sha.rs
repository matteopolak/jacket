//! The x86 SHA extensions in `#asm`: each is the instruction in the object. The programs are only
//! inspected here: the machines these tests run on need not have SHA-NI.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use jaic_llvm::{OptLevel, emit_object};
use test_support::{TempDir, process::checked, toolchain};

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/x86-sha.jai");

const INSTRUCTIONS: [&str; 7] = [
    "sha1rnds4",
    "sha1nexte",
    "sha1msg1",
    "sha1msg2",
    "sha256rnds2",
    "sha256msg1",
    "sha256msg2",
];

fn compile(source: &str) -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut c = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c
}

/// The instruction words of the disassembly of `symbol`'s function.
fn mnemonics(object: &std::path::Path, symbol: &str) -> Vec<String> {
    let text = checked(
        toolchain::command("llvm-objdump")
            .arg("-d")
            .arg(format!("--disassemble-symbols={symbol}"))
            .arg(object),
    );

    text.lines()
        .filter_map(|line| line.split('\t').nth(1))
        .filter_map(|code| code.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

fn build(c: &mut Compiler, dir: &TempDir, target: &str, level: OptLevel) -> std::path::PathBuf {
    let name = format!("{target}-{level:?}.o");
    let object = dir.join(&name);

    emit_object(
        &mut c.out.program,
        &jaic_llvm::Options {
            target: Some(target.parse().unwrap()),
            opt_level: level,
            emit_ir: Some(dir.join(name.replace(".o", ".ll"))),
            ..Default::default()
        },
        &object,
    )
    .unwrap_or_else(|e| panic!("{target}: {e}"));
    object
}

const TARGETS: [&str; 3] = [
    "x86_64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
];

#[test]
fn a_block_that_names_sha_emits_the_instruction() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha");

    for target in TARGETS {
        for level in [OptLevel::O0, OptLevel::O2] {
            let object = build(&mut c, &dir, target, level);

            for name in INSTRUCTIONS {
                let symbol = format!("{name}_hw");
                let symbol = if target.contains("apple") {
                    format!("_{symbol}")
                } else {
                    symbol
                };
                let words = mnemonics(&object, &symbol);

                assert!(
                    words.iter().any(|w| w == name),
                    "{target} {level:?} {symbol}: {words:?}"
                );
            }
        }
    }
}

/// The instruction is written as bytes, so no procedure gets the feature and LLVM cannot use the
/// extension anywhere else in it.
#[test]
fn a_block_that_names_sha_adds_no_feature_to_its_procedure() {
    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha-ir");

    build(&mut c, &dir, "x86_64-unknown-linux-gnu", OptLevel::O0);
    let ir = std::fs::read_to_string(dir.join("x86_64-unknown-linux-gnu-O0.ll")).unwrap();

    assert!(!ir.contains("\"target-features\""), "{ir}");
}
