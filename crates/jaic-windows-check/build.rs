//! Stops a Windows MSVC build of the LLVM backend that uses the dynamic C runtime.
//!
//! Windows has no shared LLVM to link: llvm-sys links the static libraries whichever feature is chosen, and
//! they use the static runtime. Mixed with the dynamic one the build links, then crashes in `free` the first
//! time native code is written: a string LLVM allocated is freed by the other runtime.
//!
//! A plain `cargo build` also has no LLVM to find there, and llvm-sys's error does not say what to run. This
//! script has no dependencies to wait for, so its message comes first.

// Cargo's variables for a build script are not the user's settings `jacket_config::env` declares.
#![allow(clippy::disallowed_methods)]

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // The target features include what RUSTFLAGS sets.
    let var = |name: &str| std::env::var(name).unwrap_or_default();

    if var("CARGO_CFG_TARGET_ENV") == "msvc"
        && !var("CARGO_CFG_TARGET_FEATURE")
            .split(',')
            .any(|feature| feature == "crt-static")
    {
        panic!(
            "a plain cargo build does not work on Windows: run `just setup` once, then `just build` \
             (or `just cargo <command>` for any cargo command), which set what LLVM needs."
        );
    }
}
