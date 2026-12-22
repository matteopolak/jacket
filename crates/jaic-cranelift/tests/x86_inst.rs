//! The `#asm` instructions that native x86-64 code runs as themselves, in Cranelift's
//! objects: each is in a small helper that the procedure calls. The programs are only inspected, so the machines these tests run on need not have the
//! extensions.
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

/// Whether `word` is the instruction `name`, with or without an AT&T size suffix (`popcntq`) or
/// the disassembler's name for the immediate (`pclmullqhqdq`).
fn is(word: &str, name: &str) -> bool {
    match word.strip_prefix(name) {
        Some("" | "w" | "l" | "q" | "b") => true,
        Some(rest) => name == "pclmul" && rest.ends_with("qdq"),
        None => false,
    }
}

#[test]
fn a_block_calls_a_helper_with_the_instruction_it_names() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let c = compile(SOURCE);
    let dir = TempDir::new("cranelift-x86-inst");

    for target in [
        "x86_64-unknown-linux-gnu",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        let object = dir.join(format!("{target}.o"));

        jaic_cranelift::emit_objects(
            &mut c.out.program.clone(),
            &jaic_native::Options {
                target: Some(target.parse().unwrap()),
                ..Default::default()
            },
            &object,
        )
        .unwrap_or_else(|e| panic!("{target}: {e}"));
        let text = checked(toolchain::command("llvm-objdump").arg("-d").arg(&object));
        let words: Vec<&str> = text
            .lines()
            .filter_map(|line| line.split('\t').nth(1))
            .filter_map(|code| code.split_whitespace().next())
            .collect();

        for (name, instruction) in INSTRUCTIONS {
            assert!(
                words.iter().any(|w| is(w, instruction)),
                "{target}: no {name}"
            );
        }
    }
}
