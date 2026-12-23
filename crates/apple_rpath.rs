// Included by the `build.rs` of each program that runs compile-time code: `jaic`, `jacket`,
// `jailsp` and `jailint`. Such code opens a system framework by its relative path as a built
// program does (`jaic-native`'s link.rs), so the program records the same rpath.
fn apple_rpath() {
    if std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|vendor| vendor == "apple") {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,/System/Library/Frameworks");
    }
}
