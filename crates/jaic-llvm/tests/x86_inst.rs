//! The `#asm` instructions that native x86-64 code runs as themselves. The programs are only
//! inspected, so the machines these tests run on need not have the extensions.
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use jaic_llvm::{OptLevel, emit_object};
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

fn build(c: &mut Compiler, dir: &TempDir, target: &str, level: OptLevel) -> std::path::PathBuf {
    let object = dir.join(format!("{target}-{level:?}.o"));

    emit_object(
        &mut c.out.program,
        &jaic_llvm::Options {
            target: Some(target.parse().unwrap()),
            opt_level: level,
            emit_ir: Some(dir.join(format!("{target}-{level:?}.ll"))),
            ..Default::default()
        },
        &object,
    )
    .unwrap_or_else(|e| panic!("{target}: {e}"));
    object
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

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-inst");

    for target in [
        "x86_64-unknown-linux-gnu",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        for level in [OptLevel::O0, OptLevel::O2] {
            let object = build(&mut c, &dir, target, level);

            for (name, instruction) in INSTRUCTIONS {
                let words = mnemonics(&object, &symbol(target, &format!("{name}_hw")));

                assert!(
                    words.iter().any(|w| is(w, instruction)),
                    "{target} {level:?} {name}: {words:?}"
                );
            }
        }
    }
}

#[test]
fn a_macro_leaves_its_callers_own_code_alone() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-inst-macro");
    let target = "x86_64-unknown-linux-gnu";
    let object = build(&mut c, &dir, target, OptLevel::O2);
    let words = mnemonics(&object, "macro_caller");

    for instruction in ["pext", "popcnt"] {
        assert_eq!(
            words.iter().filter(|w| is(w, instruction)).count(),
            1,
            "{words:?}"
        );
    }

    // With BMI2 or BMI1 allowed in the function, LLVM would pick these for the shift and mask.
    for instruction in ["shrx", "andn"] {
        assert!(!words.iter().any(|w| is(w, instruction)), "{words:?}");
    }

    let ir = std::fs::read_to_string(dir.join(format!("{target}-O2.ll"))).unwrap();

    assert!(!ir.contains("\"target-features\""), "no feature is added");
}

#[test]
fn the_bit_count_intrinsics_use_no_instruction_the_build_cpu_lacks() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-inst-portable");
    let target = "x86_64-unknown-linux-gnu";

    for level in [OptLevel::O0, OptLevel::O2] {
        let words = mnemonics(&build(&mut c, &dir, target, level), "portable_counts");

        // LLVM does write `tzcnt` here: it is `bsf` with a prefix that older processors ignore,
        // used with 64 already in the destination, so both give the same count.
        for instruction in ["popcnt", "lzcnt"] {
            assert!(
                !words.iter().any(|w| is(w, instruction)),
                "{level:?}: {words:?}"
            );
        }
    }
}

/// The carry goes in and out in one byte that is written before the other inputs are read, so
/// its register must be no input's.
#[test]
fn the_carry_output_of_adcx_and_adox_is_early_clobber() {
    let mut c = compile(SOURCE);
    let dir = TempDir::new("llvm-x86-inst-carry");
    let target = "x86_64-unknown-linux-gnu";

    build(&mut c, &dir, target, OptLevel::O0);

    let ir = std::fs::read_to_string(dir.join(format!("{target}-O0.ll"))).unwrap();

    for instruction in ["adcx", "adox"] {
        let line = ir
            .lines()
            .find(|line| line.contains(" asm ") && line.contains(instruction))
            .unwrap_or_else(|| panic!("no {instruction} assembly"));

        assert!(line.contains("\"=r,=&q,0,r,1,~{flags}\""), "{line}");
    }
}
