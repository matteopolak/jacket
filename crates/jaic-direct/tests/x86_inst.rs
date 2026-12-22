//! The `#asm` instructions that native x86-64 code runs as themselves, in the `direct` backend's
//! objects. The programs are only inspected, so the machines these tests run on need not have the
//! extensions.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::{TempDir, process::checked, toolchain};

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/x86-inst.jai");

/// (exported procedure without `_hw`, instruction)
const INSTRUCTIONS: [(&str, &str); 28] = [
    ("popcnt", "popcnt"),
    ("lzcnt", "lzcnt"),
    ("tzcnt", "tzcnt"),
    ("blsr", "blsr"),
    ("blsi", "blsi"),
    ("blsmsk", "blsmsk"),
    ("andn", "andn"),
    ("bextr", "bextr"),
    ("bzhi", "bzhi"),
    ("pdep", "pdep"),
    ("pext", "pext"),
    ("shlx", "shlx"),
    ("shrx", "shrx"),
    ("sarx", "sarx"),
    ("rorx", "rorx"),
    ("mulx", "mulx"),
    ("crc32", "crc32"),
    ("adcx", "adcx"),
    ("adox", "adox"),
    ("movbe", "movbe"),
    ("movbe_store", "movbe"),
    ("aesenc", "aesenc"),
    ("aesenclast", "aesenclast"),
    ("aesdec", "aesdec"),
    ("aesdeclast", "aesdeclast"),
    ("aesimc", "aesimc"),
    ("aeskeygenassist", "aeskeygenassist"),
    ("pclmulqdq", "pclmul"),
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

/// Whether `word` is the instruction `name`, with or without an AT&T size suffix (`popcntq`) or
/// the disassembler's name for the immediate (`pclmullqhqdq`).
fn is(word: &str, name: &str) -> bool {
    match word.strip_prefix(name) {
        Some("" | "w" | "l" | "q" | "b") => true,
        Some(rest) => name == "pclmul" && rest.ends_with("qdq"),
        None => false,
    }
}

fn symbol(target: &str, name: &str) -> String {
    if target.contains("apple") {
        format!("_{name}")
    } else {
        name.to_string()
    }
}

#[test]
fn a_block_emits_the_instruction_it_names() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let c = compile(SOURCE);
    let dir = TempDir::new("direct-x86-inst");

    for target in [
        "x86_64-unknown-linux-gnu",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        let objects: Vec<PathBuf> = jaic_direct::emit_objects(
            &mut c.out.program.clone(),
            &jaic_native::Options {
                target: Some(target.parse().unwrap()),
                ..Default::default()
            },
            &dir.join(format!("{target}.o")),
        )
        .unwrap_or_else(|e| panic!("{target}: {e}"));

        for (name, instruction) in INSTRUCTIONS {
            let symbol = symbol(target, &format!("{name}_hw"));
            let words: Vec<String> = objects
                .iter()
                .flat_map(|object| mnemonics(object, &symbol))
                .collect();

            assert!(
                words.iter().any(|w| is(w, instruction)),
                "{target} {name}: {words:?}"
            );
        }
    }
}
