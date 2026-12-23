//! Records the rpath compile-time code needs on Apple systems.

// A build script reads cargo's variables, not the tools' own (`jacket_config::env`).
#![allow(clippy::disallowed_methods)]

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // Compile-time code opens a system framework by its relative path as a built program does
    // (`jaic-native`'s link.rs), so this program records the same rpath.
    if std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|vendor| vendor == "apple") {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,/System/Library/Frameworks");
    }
}
