// Ours: jaic's x86-64 machine instruction encoding
//! The x86 SHA extensions in `#asm`, in the `direct` backend's objects. The programs are only
//! inspected: the machines these tests run on need not have SHA-NI.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::{TempDir, process::checked, toolchain};

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/x86-sha.jai");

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
fn mnemonics(object: &Path, symbol: &str) -> Vec<String> {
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

#[test]
fn a_macro_that_names_sha_does_not_spread_it_to_its_caller() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    // Only the macro and its caller, which the object then holds alone.
    let source: String = SOURCE
        .lines()
        .skip_while(|l| !l.starts_with("// A macro"))
        .take_while(|l| !l.starts_with("// Without"))
        .map(|l| format!("{l}\n"))
        .collect();
    let c = compile(&source);
    let dir = TempDir::new("direct-x86-sha-macro");
    let objects: Vec<PathBuf> = jaic_direct::emit_objects(
        &mut c.out.program.clone(),
        &jaic_native::Options {
            target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
            ..Default::default()
        },
        &dir.join("macro.o"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let words: Vec<String> = objects
        .iter()
        .flat_map(|object| mnemonics(object, "sha_macro_caller"))
        .collect();
    let count = |name| words.iter().filter(|w| *w == name).count();

    assert_eq!(count("sha256msg1"), 1, "{words:?}");
    assert_eq!(count("sha256msg2"), 0, "{words:?}");
}
