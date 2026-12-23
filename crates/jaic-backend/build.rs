// Cargo tells a build script about the target only through its environment.
#![allow(clippy::disallowed_methods)]

// The library records the name it is loaded by beside `jaic`; without this it records the path
// cargo built it at.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|vendor| vendor == "apple") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/libjaic_backend.dylib");
    }
}
