//! The x86 SHA extensions in `#asm`, in Cranelift's objects: a procedure whose block names `SHA`
//! calls a small helper holding the instruction, and any other block computes it with ordinary
//! operations. The programs are only inspected: the machines these tests run on need not have
//! SHA-NI.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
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

fn program(source: &str) -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    // Failed checks name their source file, so the program comes from one.
    fs.insert("/app/main.jai", source.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

fn object(c: &Compiler, target: &str, path: &std::path::Path) {
    jaic_cranelift::emit_objects(
        &mut c.out.program.clone(),
        &jaic_native::Options {
            target: Some(target.parse().unwrap()),
            ..Default::default()
        },
        path,
    )
    .unwrap_or_else(|e| panic!("{target}: {e}"));
}

/// The instruction mnemonics of the object's disassembly.
fn mnemonics(path: &std::path::Path) -> Vec<String> {
    checked(toolchain::command("llvm-objdump").arg("-d").arg(path))
        .lines()
        .filter_map(|line| line.split('\t').nth(1))
        .filter_map(|code| code.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

#[test]
fn a_block_that_names_sha_calls_a_helper_with_the_instruction() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let c = program(SOURCE);
    let dir = TempDir::new("cranelift-x86-sha");

    for target in [
        "x86_64-unknown-linux-gnu",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        let path = dir.join(format!("{target}.o"));

        object(&c, target, &path);
        let words = mnemonics(&path);

        for name in INSTRUCTIONS {
            assert!(words.iter().any(|w| w == name), "{target}: no {name}");
        }
    }
}

#[test]
fn a_block_that_does_not_name_sha_computes_the_instruction() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let source = SOURCE
        .lines()
        .skip_while(|l| !l.contains("without `SHA`"))
        .collect::<Vec<_>>()
        .join("\n");
    let c = program(&source);
    let dir = TempDir::new("cranelift-x86-sha-plain");
    let path = dir.join("plain.o");

    object(&c, "x86_64-unknown-linux-gnu", &path);
    let words = mnemonics(&path);

    assert!(!words.is_empty());
    assert!(
        !words.iter().any(|w| INSTRUCTIONS.contains(&w.as_str())),
        "{words:?}"
    );
}

#[test]
fn other_architectures_compute_the_instruction() {
    let c = program(SOURCE);
    let dir = TempDir::new("cranelift-x86-sha-arm");

    for target in ["aarch64-unknown-linux-gnu", "aarch64-apple-darwin"] {
        object(&c, target, &dir.join(format!("{target}.o")));
    }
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
    let c = program(&source);
    let dir = TempDir::new("cranelift-x86-sha-macro");
    let path = dir.join("macro.o");

    object(&c, "x86_64-unknown-linux-gnu", &path);
    let words = mnemonics(&path);

    assert!(words.iter().any(|w| w == "sha256msg1"), "{words:?}");
    assert!(!words.iter().any(|w| w == "sha256msg2"), "{words:?}");
}
