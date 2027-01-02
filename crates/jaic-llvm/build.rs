//! Finds which optional LLVM backends the linked LLVM was built with and sets
//! `llvm_backend = "<name>"` for each, so `machine.rs` registers only backends that link, and
//! sets `JAIC_LLVM_VERSION` to the linked LLVM's version (`jaic_llvm::VERSION`).
//! Official Windows releases, for one, have no `AVR`, `PowerPC` or `SystemZ` backend.

// Cargo's variables for a build script are not the user's settings `jacket_config::env` declares.
#![allow(clippy::disallowed_methods)]

use std::process::Command;

/// The backends jaic can use that some LLVM builds leave out, as `llvm-config --targets-built`
/// names them, and the cfg value each sets.
const OPTIONAL: [(&str, &str); 3] = [
    ("AVR", "avr"),
    ("PowerPC", "powerpc"),
    ("SystemZ", "systemz"),
];

/// Stops a Windows MSVC build that uses the dynamic C runtime.
///
/// Windows has no shared LLVM to link: llvm-sys links the static libraries whichever feature is chosen, and
/// they use the static runtime. Mixed with the dynamic one the build links, then crashes in `free` the first
/// time native code is written: a string LLVM allocated is freed by the other runtime. The target features
/// come from `CARGO_CFG_TARGET_FEATURE`, which includes what RUSTFLAGS sets.
fn require_static_crt_on_msvc() {
    let var = |name: &str| std::env::var(name).unwrap_or_default();

    if var("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }

    if var("CARGO_CFG_TARGET_FEATURE")
        .split(',')
        .any(|f| f == "crt-static")
    {
        return;
    }

    panic!(
        "a Windows build needs the static C runtime, which `just build` sets: run `just setup` once, then \
         `just build` (or `just cargo <command>` for any cargo command)."
    );
}

/// The file a program name stands for: `program` when it names a file (or has a folder), else
/// the first match on `PATH`, else `program` as given.
fn on_path(program: &str) -> std::path::PathBuf {
    let given = std::path::PathBuf::from(program);

    if given.components().count() > 1 || given.is_file() {
        return given;
    }

    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
        .unwrap_or(given)
}

fn main() {
    require_static_crt_on_msvc();

    let values: Vec<String> = OPTIONAL.iter().map(|(_, v)| format!("\"{v}\"")).collect();

    println!(
        "cargo::rustc-check-cfg=cfg(llvm_backend, values({}))",
        values.join(", ")
    );
    // llvm-sys exports the llvm-config it linked against (its `links = "llvm-23"`).
    let Ok(config) = std::env::var("DEP_LLVM_23_CONFIG_PATH") else {
        return;
    };

    // A bare name such as `llvm-config` would be read as a file of this package, which is missing,
    // and cargo would run this script and relink everything that depends on it on every build.
    println!("cargo::rerun-if-changed={}", on_path(&config).display());
    let version = Command::new(&config)
        .arg("--version")
        .output()
        .unwrap_or_else(|e| panic!("could not run {config} --version: {e}"));

    assert!(version.status.success(), "{config} --version failed");
    println!(
        "cargo::rustc-env=JAIC_LLVM_VERSION={}",
        String::from_utf8_lossy(&version.stdout).trim()
    );
    let output = Command::new(&config)
        .arg("--targets-built")
        .output()
        .unwrap_or_else(|e| panic!("could not run {config} --targets-built: {e}"));

    assert!(
        output.status.success(),
        "{config} --targets-built failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let built = String::from_utf8_lossy(&output.stdout);

    for (name, value) in OPTIONAL {
        if built.split_whitespace().any(|t| t == name) {
            println!("cargo::rustc-cfg=llvm_backend=\"{value}\"");
        }
    }
}
