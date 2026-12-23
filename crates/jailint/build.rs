//! Records the rpath compile-time code needs on Apple systems (`../apple_rpath.rs`).

// A build script reads cargo's variables, not the tools' own (`jacket_config::env`).
#![allow(clippy::disallowed_methods)]

include!("../apple_rpath.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../apple_rpath.rs");
    apple_rpath();
}
