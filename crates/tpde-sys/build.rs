//! Builds TPDE and the compiler for jaic IR from `vendor/` with `cmake` (`CMakeLists.txt`) against
//! the LLVM install jaic is built with (`LLVM_SYS_<major><minor>_PREFIX`, as `llvm-sys` reads it,
//! else `llvm-config` on `PATH`), and links the static libraries it makes. Needs `cmake`, Python 3
//! and that LLVM's `clang`, which compiles TPDE and the template its instruction encoders are
//! derived from. Nothing of LLVM is linked into the result.
//!
//! The compiler writes x86-64 Linux code and runs there: for any other target nothing is built,
//! and `jai::compile_x64` says so.

// Cargo's variables for a build script are not the user's settings `jacket_config::env` declares.
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    println!("cargo::rustc-check-cfg=cfg(tpde_native)");

    if os != "linux" || arch != "x86_64" {
        return;
    }

    println!("cargo::rustc-cfg=tpde_native");
    let config = llvm_config_path();
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let build = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("cmake");
    let bin = PathBuf::from(llvm_config(&config, "--bindir"));
    let clang = tool(&bin, "clang");
    let clang_cxx = tool(&bin, "clang++");

    println!("cargo::rerun-if-changed={config}");

    for path in [
        "CMakeLists.txt",
        "src/capture.cpp",
        "src/capture.hpp",
        "src/sections.h",
        "src/jai",
        "vendor",
    ] {
        println!("cargo::rerun-if-changed={}", crate_dir.join(path).display());
    }

    run(Command::new(cmake())
        .arg("-S")
        .arg(&crate_dir)
        .arg("-B")
        .arg(&build)
        .arg("-DCMAKE_BUILD_TYPE=Release")
        .arg(format!("-DLLVM_DIR={}", llvm_config(&config, "--cmakedir")))
        .arg(format!("-DTPDE_CLANG={}", clang.display()))
        .arg(format!("-DCMAKE_C_COMPILER={}", clang.display()))
        .arg(format!("-DCMAKE_CXX_COMPILER={}", clang_cxx.display())));
    let jobs = std::env::var("NUM_JOBS").unwrap_or_else(|_| "4".into());

    run(Command::new(cmake())
        .arg("--build")
        .arg(&build)
        .arg("--target")
        .arg("tpde_jai")
        .arg("--parallel")
        .arg(jobs));

    println!(
        "cargo::rustc-link-search=native={}",
        build.join("lib").display()
    );

    for lib in ["tpde_jai", "tpde_capture", "tpde", "fadec", "disarm64"] {
        println!("cargo::rustc-link-lib=static={lib}");
    }

    println!("cargo::rustc-link-lib=stdc++");
}

/// The `llvm-config` of the LLVM install jaic is built with: the one in the prefix named by
/// `LLVM_SYS_<major><minor>_PREFIX`, else the one on `PATH`.
fn llvm_config_path() -> String {
    let prefix = std::env::vars().find_map(|(name, value)| {
        let named = name.starts_with("LLVM_SYS_") && name.ends_with("_PREFIX");

        println!("cargo::rerun-if-env-changed={name}");
        (named && !value.is_empty()).then_some(value)
    });

    match prefix {
        Some(prefix) => Path::new(&prefix)
            .join("bin")
            .join("llvm-config")
            .display()
            .to_string(),
        None => "llvm-config".into(),
    }
}

/// `cmake`, or `$CMAKE` when set.
fn cmake() -> String {
    println!("cargo::rerun-if-env-changed=CMAKE");
    std::env::var("CMAKE").unwrap_or_else(|_| "cmake".into())
}

fn llvm_config(config: &str, flag: &str) -> String {
    let output = Command::new(config)
        .arg(flag)
        .output()
        .unwrap_or_else(|e| panic!("could not run {config} {flag}: {e}"));

    assert!(output.status.success(), "{config} {flag} failed");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// `name` in LLVM's `bin/`. TPDE must be built by the Clang of the LLVM it links: its encoders
/// are derived from that Clang's machine code.
fn tool(bin: &Path, name: &str) -> PathBuf {
    let path = bin.join(name);

    assert!(
        path.exists(),
        "{} is missing: tpde-sys needs the Clang of the LLVM at {} (install LLVM's clang package)",
        path.display(),
        bin.display()
    );
    path
}

fn run(command: &mut Command) {
    let status = command.status().unwrap_or_else(|e| {
        panic!("could not run {command:?}: {e} (tpde-sys needs CMake 3.22 or newer)")
    });

    assert!(status.success(), "{command:?} failed");
}
