//! `cpuid` and `xgetbv` in Cranelift's objects: the instruction is in the object for each x86-64
//! target, and on an x86-64 host (or macOS, which translates x86-64 programs) `cpuid` runs.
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

#[test]
fn cpuid_and_xgetbv_are_in_the_object_for_x86_64_targets() {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let dir = TempDir::new("cranelift-x86-machine");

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

            object(&c, target, &path);
            let disassembly = checked(toolchain::command("llvm-objdump").arg("-d").arg(&path));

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
    let dir = TempDir::new("cranelift-cpuid");
    let obj = dir.join("cpuid.o");
    let exe = dir.join(format!("cpuid{}", std::env::consts::EXE_SUFFIX));

    object(&c, target, &obj);
    let mut driver = toolchain::command("clang");

    if cfg!(target_os = "macos") {
        driver.args(["-arch", "x86_64"]);
    }

    driver
        .args(["-std=c11", "-O0"])
        .arg(root.join("tests/compiler/semantics/cpuid-driver.c"))
        .arg(&obj)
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

    let dir = TempDir::new("cranelift-x86-machine-all");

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

            object(&c, target, &path);
            let disassembly = checked(
                toolchain::command("llvm-objdump")
                    .args(["-d", "--x86-asm-syntax=intel"])
                    .arg(&path),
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
    let dir = TempDir::new("cranelift-x86-machine-forms");

    for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"] {
        let path = dir.join(format!("{target}.o"));

        object(&c, target, &path);
        let disassembly = checked(
            toolchain::command("llvm-objdump")
                .args(["-d", "--x86-asm-syntax=intel"])
                .arg(&path),
        );
        let has = |text: &str| disassembly.lines().any(|line| line.contains(text));

        for form in [
            "rdrand\tax",
            "rdrand\teax",
            "rdrand\trax",
            "rdseed\tax",
            "rdseed\teax",
            "rdseed\trax",
            "prefetcht0\tbyte ptr [r",
            "prefetcht1\tbyte ptr [r",
            "prefetcht2\tbyte ptr [r",
            "prefetchnta\tbyte ptr [r",
            "setb\tdl",
        ] {
            assert!(has(form), "{target}: missing {form:?}: {disassembly}");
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
    let dir = TempDir::new("cranelift-x86-machine-run");
    let obj = dir.join("machine.o");
    let exe = dir.join(format!("machine{}", std::env::consts::EXE_SUFFIX));

    object(&c, target, &obj);
    let mut driver = toolchain::command("clang");

    if cfg!(target_os = "macos") {
        driver.args(["-arch", "x86_64"]);
    }

    driver
        .args(["-std=c11", "-O0"])
        .arg(root.join("tests/compiler/semantics/x86-machine-driver.c"))
        .arg(&obj)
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
    let dir = TempDir::new("cranelift-eh-frame");

    for (target, has) in [
        ("x86_64-unknown-linux-gnu", true),
        ("x86_64-apple-darwin", false),
    ] {
        let path = dir.join(format!("{target}.o"));

        object(&c, target, &path);
        let sections = checked(toolchain::command("llvm-objdump").arg("-h").arg(&path));

        assert_eq!(sections.contains(".eh_frame"), has, "{target}: {sections}");

        // Entries find their functions by relative relocation, as a PIE link needs.
        if has && toolchain::require_all(&["llvm-readelf"]) {
            let relocs = checked(toolchain::command("llvm-readelf").arg("-r").arg(&path));

            assert!(
                relocs.contains(".rela.eh_frame") && relocs.contains("R_X86_64_PC32"),
                "{target}: {relocs}"
            );
        }
    }
}

/// An instruction the target lacks is reported as unsupported, at its function, so the build goes
/// to LLVM.
#[test]
fn cpuid_is_unsupported_off_x86_64() {
    let c = program(include_str!("../../../tests/compiler/semantics/cpuid.jai"));
    let dir = TempDir::new("cranelift-cpuid-arm");
    let error = jaic_cranelift::emit_objects(
        &mut c.out.program.clone(),
        &jaic_native::Options {
            target: Some("aarch64-unknown-linux-gnu".parse().unwrap()),
            ..Default::default()
        },
        &dir.join("cpuid.o"),
    )
    .expect_err("arm64 has no cpuid");

    assert!(
        matches!(
            error,
            jaic_cranelift::Error::Unsupported {
                place: Some(_),
                ..
            }
        ),
        "{error}"
    );
    assert!(error.to_string().contains("CpuId"), "{error}");
}

/// The other x86-64 instructions are unsupported off x86-64 too, each reported at its function.
#[test]
fn machine_instructions_are_unsupported_off_x86_64() {
    for source in [
        include_str!("../../../tests/compiler/semantics/x86-machine.jai"),
        include_str!("../../../tests/compiler/semantics/x86-syscall.jai"),
    ] {
        let c = program(source);
        let dir = TempDir::new("cranelift-machine-arm");
        let error = jaic_cranelift::emit_objects(
            &mut c.out.program.clone(),
            &jaic_native::Options {
                target: Some("aarch64-unknown-linux-gnu".parse().unwrap()),
                ..Default::default()
            },
            &dir.join("machine.o"),
        )
        .expect_err("arm64 has none of these instructions");

        assert!(
            matches!(
                error,
                jaic_cranelift::Error::Unsupported {
                    place: Some(_),
                    ..
                }
            ),
            "{error}"
        );
        assert!(error.to_string().contains("`#asm` instruction"), "{error}");
    }
}
