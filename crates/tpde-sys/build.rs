//! Builds TPDE's LLVM front end from `vendor/` with `cmake` (`CMakeLists.txt`) against the LLVM
//! that `llvm-sys` links, and links the static libraries it makes. Needs `cmake`, Python 3 and that
//! LLVM's `clang`, which compiles TPDE and the template its instruction encoders are derived from.

// Cargo's variables for a build script are not the user's settings `jacket_config::env` declares.
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let host = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    assert!(
        host == "linux" || host == "macos",
        "tpde-sys builds on Linux and macOS hosts only; build jaic without the `tpde` feature here"
    );
    // llvm-sys exports the llvm-config it linked against (its `links = "llvm-23"`).
    let config = std::env::var("DEP_LLVM_23_CONFIG_PATH")
        .expect("llvm-sys did not say which llvm-config it used (DEP_LLVM_23_CONFIG_PATH)");
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let build = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("cmake");
    let bin = PathBuf::from(llvm_config(&config, "--bindir"));
    let clang = tool(&bin, "clang");
    let clang_cxx = tool(&bin, "clang++");

    println!("cargo::rerun-if-changed={config}");

    for path in [
        "CMakeLists.txt",
        "src/shim.cpp",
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
        .arg("tpde_llvm")
        .arg("--target")
        .arg("tpde_jai")
        .arg("--parallel")
        .arg(jobs));

    println!(
        "cargo::rustc-link-search=native={}",
        build.join("lib").display()
    );

    for lib in [
        "tpde_llvm",
        "tpde_jai",
        "tpde_capture",
        "tpde",
        "fadec",
        "disarm64",
    ] {
        println!("cargo::rustc-link-lib=static={lib}");
    }

    println!(
        "cargo::rustc-link-lib={}",
        if host == "macos" {
            "c++"
        } else {
            "stdc++"
        }
    );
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
