//! The x86 SHA extensions in `#asm`: a block that names `SHA` (or a build for a CPU that has them)
//! compiles each instruction to the instruction; any other block computes it with ordinary
//! operations. The programs are only inspected here: the machines these tests run on need not
//! have SHA-NI.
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

fn build(
    c: &mut Compiler,
    dir: &TempDir,
    target: &str,
    level: OptLevel,
    cpu: Option<&str>,
    features: Option<&str>,
) -> std::path::PathBuf {
    let name = format!(
        "{target}-{level:?}-{}.o",
        cpu.unwrap_or(features.unwrap_or(""))
    );
    let object = dir.join(&name);

    emit_object(
        &mut c.out.program,
        &jaic_llvm::Options {
            target: Some(target.parse().unwrap()),
            opt_level: level,
            emit_ir: Some(dir.join(name.replace(".o", ".ll"))),
            cpu: cpu.map(str::to_string),
            features: features.map(str::to_string),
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
            let object = build(&mut c, &dir, target, level, None, None);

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

/// Inline assembly, so that no procedure gets the feature and LLVM cannot use the extension
/// anywhere else in it.
#[test]
fn a_block_that_names_sha_adds_no_feature_to_its_procedure() {
    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha-ir");

    build(
        &mut c,
        &dir,
        "x86_64-unknown-linux-gnu",
        OptLevel::O0,
        None,
        None,
    );
    let ir = std::fs::read_to_string(dir.join("x86_64-unknown-linux-gnu-O0-.ll")).unwrap();

    for instruction in INSTRUCTIONS {
        assert!(
            ir.contains(&format!("asm \"{instruction} ")),
            "{instruction} is not in the IR"
        );
    }

    assert!(!ir.contains("\"target-features\""), "{ir}");
}

#[test]
fn a_macro_that_names_sha_does_not_spread_it_to_its_caller() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha-macro");

    for level in [OptLevel::O0, OptLevel::O2] {
        let object = build(&mut c, &dir, "x86_64-unknown-linux-gnu", level, None, None);
        let words = mnemonics(&object, "sha_macro_caller");
        let count = |name| words.iter().filter(|w| *w == name).count();

        assert_eq!(count("sha256msg1"), 1, "{level:?}: {words:?}");
        assert_eq!(count("sha256msg2"), 0, "{level:?}: {words:?}");
    }
}

#[test]
fn a_block_that_does_not_name_sha_computes_the_instruction() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha-plain");

    for level in [OptLevel::O0, OptLevel::O2] {
        let object = build(&mut c, &dir, "x86_64-unknown-linux-gnu", level, None, None);
        let words = mnemonics(&object, "sha256msg1_plain");

        assert!(!words.is_empty(), "{level:?}: no code");
        assert!(
            !words.iter().any(|w| INSTRUCTIONS.contains(&w.as_str())),
            "{level:?}: {words:?}"
        );
    }
}

#[test]
fn a_build_for_a_cpu_with_sha_extensions_uses_them_in_every_block() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha-cpu");

    for (cpu, features) in [(Some("znver2"), None), (None, Some("+sha"))] {
        let object = build(
            &mut c,
            &dir,
            "x86_64-unknown-linux-gnu",
            OptLevel::O2,
            cpu,
            features,
        );
        let words = mnemonics(&object, "sha256msg1_plain");

        assert!(
            words.iter().any(|w| w == "sha256msg1"),
            "{cpu:?} {features:?}: {words:?}"
        );
    }
}

#[test]
fn a_target_without_the_extensions_still_builds() {
    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-sha-arm");

    for target in ["aarch64-unknown-linux-gnu", "wasm64-unknown-unknown"] {
        build(&mut c, &dir, target, OptLevel::O2, None, None);
    }
}
