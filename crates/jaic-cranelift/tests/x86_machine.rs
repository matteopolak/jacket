//! `cpuid` and `xgetbv` in Cranelift's objects: the instruction is in the object for each x86-64
//! target, and on an x86-64 host (or macOS, which translates x86-64 programs) `cpuid` runs.
use std::rc::Rc;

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
    let mut c = Compiler::new(options, Rc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

fn object(c: &Compiler, target: &str, path: &std::path::Path) {
    jaic_cranelift::emit_objects(
        &c.out.program,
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
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let dir = TempDir::new("cranelift-cpuid");
    let obj = dir.join("cpuid.o");
    let exe = dir.join("cpuid");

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
