//! `cpuid`, `xgetbv` and the other x86-64 machine instructions in the `direct` backend's objects: the instruction is in the object for each x86-64
//! target, and on an x86-64 host (or macOS, which translates x86-64 programs) `cpuid` runs.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::{TempDir, process::checked, toolchain};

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

/// The objects of `c` for `target`, written beside `path`.
fn object(c: &Compiler, target: &str, path: &Path) -> Vec<PathBuf> {
    jaic_direct::emit_objects(
        &mut c.out.program.clone(),
        &jaic_native::Options {
            target: Some(target.parse().unwrap()),
            ..Default::default()
        },
        path,
    )
    .unwrap_or_else(|e| panic!("{target}: {e}"))
}

/// `llvm-objdump` over every one of `objects`.
fn objdump(args: &[&str], objects: &[PathBuf]) -> String {
    checked(toolchain::command("llvm-objdump").args(args).args(objects))
}

#[test]
fn cpuid_and_xgetbv_are_in_the_object_for_x86_64_targets() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let dir = TempDir::new("direct-x86-machine");

    for (source, mnemonic) in [
        (
            include_str!("../../../tests/compiler/semantics/cpuid.jai"),
            "cpuid",
        ),
        (
            include_str!("../../../tests/compiler/semantics/xgetbv.jai"),
            "xgetbv",
        ),
    ] {
        let c = program(source);

        for target in ["x86_64-apple-darwin", "x86_64-unknown-linux-gnu"] {
            let path = dir.join(format!("{mnemonic}-{target}.o"));

            let disassembly = objdump(&["-d"], &object(&c, target, &path));

            assert!(
                disassembly
                    .lines()
                    .any(|line| line.split_whitespace().any(|word| word == mnemonic)),
                "{target}: {disassembly}"
            );
        }
    }
}

#[cfg(any(target_arch = "x86_64", target_os = "macos"))]
#[test]
fn cpuid_runs_and_matches_the_c_driver() {
    if !toolchain::require_all(&["clang"]) {
        return;
    }

    let root = test_support::repo::root();
    let c = program(include_str!("../../../tests/compiler/semantics/cpuid.jai"));
    let target = if cfg!(target_os = "macos") {
        "x86_64-apple-darwin"
    } else if cfg!(windows) {
        "x86_64-pc-windows-msvc"
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let dir = TempDir::new("direct-cpuid");
    let obj = dir.join("cpuid.o");
    let exe = dir.join(format!("cpuid{}", std::env::consts::EXE_SUFFIX));

    let objects = object(&c, target, &obj);
    let mut driver = toolchain::command("clang");

    if cfg!(target_os = "macos") {
        driver.args(["-arch", "x86_64"]);
    }

    driver
        .args(["-std=c11", "-O0"])
        .arg(root.join("tests/compiler/semantics/cpuid-driver.c"))
        .args(&objects)
        .arg("-o")
        .arg(&exe);
    checked(&mut driver);
    assert!(checked(&mut std::process::Command::new(exe)).contains("CPUID hardware registers"));
}

/// Every x86-64 machine instruction of the ISA fixture is in the object for each x86-64 target,
/// and the whole fixture compiles (no instruction is left to LLVM).
#[test]
fn every_machine_instruction_is_in_the_object_for_x86_64_targets() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let dir = TempDir::new("direct-x86-machine-all");

    for (source, instructions) in [
        (
            include_str!("../../../tests/compiler/semantics/x86-machine.jai"),
            &[
                "mfence",
                "lfence",
                "sfence",
                "pause",
                "prefetcht0",
                "prefetcht1",
                "prefetcht2",
                "prefetchnta",
                "rdtsc",
                "rdtscp",
                "rdrand",
                "rdseed",
            ][..],
        ),
        (
            include_str!("../../../tests/compiler/semantics/x86-syscall.jai"),
            &["syscall"][..],
        ),
    ] {
        let c = program(source);

        for target in [
            "x86_64-apple-darwin",
            "x86_64-unknown-linux-gnu",
            "x86_64-pc-windows-msvc",
        ] {
            let path = dir.join(format!("{}-{target}.o", instructions[0]));

            let disassembly = objdump(
                &["-d", "--x86-asm-syntax=intel"],
                &object(&c, target, &path),
            );

            for instruction in instructions {
                assert!(
                    disassembly
                        .lines()
                        .any(|line| line.split_whitespace().any(|word| word == *instruction)),
                    "{target}: missing {instruction}: {disassembly}"
                );
            }
        }
    }
}

/// The size in bits of an x86-64 register by its Intel name.
fn width(register: &str) -> u8 {
    match register.as_bytes() {
        [b'e', ..] | [b'r', .., b'd'] => 32,
        [b'r', .., b'w'] | [_, b'x' | b'i' | b'p'] => 16,
        [b'r', ..] => 64,
        _ => 8,
    }
}

/// The operand sizes of `rdrand` and `rdseed` and the hints of the prefetches are the ones the
/// fixture names, not a neighbouring form.
#[test]
fn random_widths_and_prefetch_hints_are_the_requested_ones() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let c = program(include_str!(
        "../../../tests/compiler/semantics/x86-machine.jai"
    ));
    let dir = TempDir::new("direct-x86-machine-forms");

    for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"] {
        let path = dir.join(format!("{target}.o"));

        let disassembly = objdump(
            &["-d", "--x86-asm-syntax=intel"],
            &object(&c, target, &path),
        );
        // The width of the register each form writes, whichever register that is.
        let widths = |name: &str| -> Vec<u8> {
            disassembly
                .lines()
                .filter_map(|line| line.split_once(&format!("\t{name}\t")))
                .map(|(_, register)| width(register.trim()))
                .collect()
        };

        for name in ["rdrand", "rdseed"] {
            for bits in [16, 32, 64] {
                assert!(
                    widths(name).contains(&bits),
                    "{target}: no {bits}-bit {name}: {disassembly}"
                );
            }
        }

        for form in [
            "prefetcht0\tbyte ptr [r",
            "prefetcht1\tbyte ptr [r",
            "prefetcht2\tbyte ptr [r",
            "prefetchnta\tbyte ptr [r",
            "setb\t",
        ] {
            assert!(
                disassembly.contains(form),
                "{target}: missing {form:?}: {disassembly}"
            );
        }
    }
}

/// The instructions run: the C driver (`x86-machine-driver.c`) calls each fixture function after
/// checking, with the real CPUID, that the CPU has the instruction.
#[cfg(any(target_arch = "x86_64", target_os = "macos"))]
#[test]
fn machine_instructions_run_and_match_the_c_driver() {
    if !toolchain::require_all(&["clang"]) {
        return;
    }

    let root = test_support::repo::root();
    let c = program(include_str!(
        "../../../tests/compiler/semantics/x86-machine.jai"
    ));
    let target = if cfg!(target_os = "macos") {
        "x86_64-apple-darwin"
    } else if cfg!(windows) {
        "x86_64-pc-windows-msvc"
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let dir = TempDir::new("direct-x86-machine-run");
    let obj = dir.join("machine.o");
    let exe = dir.join(format!("machine{}", std::env::consts::EXE_SUFFIX));

    let objects = object(&c, target, &obj);
    let mut driver = toolchain::command("clang");

    if cfg!(target_os = "macos") {
        driver.args(["-arch", "x86_64"]);
    }

    driver
        .args(["-std=c11", "-O0"])
        .arg(root.join("tests/compiler/semantics/x86-machine-driver.c"))
        .args(&objects)
        .arg("-o")
        .arg(&exe);
    checked(&mut driver);
    assert!(checked(&mut std::process::Command::new(exe)).contains("CPUID TSC="));
}

/// Linux objects carry `.eh_frame`, which glibc's `backtrace` reads to walk the stack; macOS ones
/// do not (its `backtrace` follows frame pointers).
#[test]
fn linux_objects_carry_call_frame_information() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let c = program(include_str!("../../../tests/compiler/semantics/cpuid.jai"));
    let dir = TempDir::new("direct-eh-frame");

    for (target, has) in [
        ("x86_64-unknown-linux-gnu", true),
        ("x86_64-apple-darwin", false),
    ] {
        let path = dir.join(format!("{target}.o"));

        let objects = object(&c, target, &path);
        let sections = objdump(&["-h"], &objects);

        assert_eq!(sections.contains(".eh_frame"), has, "{target}: {sections}");

        // Entries find their functions by relative relocation, as a PIE link needs.
        if has && toolchain::require_all(&["llvm-readelf"]) {
            let relocs = checked(toolchain::command("llvm-readelf").arg("-r").args(&objects));

            assert!(
                relocs.contains(".rela.eh_frame") && relocs.contains("R_X86_64_PC32"),
                "{target}: {relocs}"
            );
        }
    }
}
