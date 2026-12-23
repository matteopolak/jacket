//! Ours: a program built with the Cranelift or the `direct` code generator reads its constants, and
//! the startup code reads the runtime configuration the object holds, and it runs: the constants are
//! reached through relocations whose addends the linker must apply.
use std::process::Command;

use test_support::TempDir;

use super::{cranelift_builds_here, exe_path, jaic};

#[test]
fn a_cranelift_build_reads_its_constants_and_runtime_configuration() {
    if cranelift_builds_here() {
        reads_its_constants("cranelift");
    }
}

#[test]
fn a_direct_build_reads_its_constants_and_runtime_configuration() {
    reads_its_constants("direct");
}

fn reads_its_constants(backend: &str) {
    let dir = TempDir::new(&format!("native-constants-{backend}"));
    let program = dir.join("constants.jai");

    std::fs::write(
        &program,
        "#import \"Basic\";\nmain :: () {\n    print(\"%, %\\n\", \"first constant\", \"second constant\");\n    exit(0);\n}\n",
    )
    .unwrap();

    let exe = exe_path(&dir, "constants");
    let build = jaic!()
        .arg(&program)
        .args(["-backend", backend, "-exe"])
        .arg(&exe)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success(), "{:?}", run.status);
    assert!(
        String::from_utf8_lossy(&run.stdout).starts_with("first constant, second constant"),
        "{}",
        String::from_utf8_lossy(&run.stdout)
    );
}

/// A Linux executable and a shared library built with Cranelift or `direct` carry no text relocations, which
/// a position independent link has no room for: every reference to the object's own constants is
/// relative to the instruction.
#[test]
#[cfg(target_os = "linux")]
fn cranelift_builds_on_linux_have_no_text_relocations() {
    no_text_relocations("cranelift");
}

#[test]
#[cfg(target_os = "linux")]
fn direct_builds_on_linux_have_no_text_relocations() {
    no_text_relocations("direct");
}

#[cfg(target_os = "linux")]
fn no_text_relocations(backend: &str) {
    let Ok(readelf) = Command::new("readelf").arg("--version").output() else {
        return;
    };

    assert!(readelf.status.success());

    let dir = TempDir::new(&format!("native-textrel-{backend}"));
    let program = dir.join("textrel.jai");

    std::fs::write(
        &program,
        "#import \"Basic\";\nmain :: () { print(\"%\\n\", \"a constant\"); }\nexported :: () -> string #program_export { return \"another constant\"; }\n",
    )
    .unwrap();

    for (name, flag) in [("textrel", None), ("libtextrel.so", Some("-shared"))] {
        let output = dir.join(name);
        let mut build = jaic!();

        build
            .arg(&program)
            .args(["-backend", backend, "-exe"])
            .arg(&output)
            .args(flag);

        let build = build.output().unwrap();

        assert!(
            build.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let dynamic = Command::new("readelf")
            .arg("-d")
            .arg(&output)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&dynamic.stdout);

        assert!(!text.contains("TEXTREL"), "{name}: {text}");
    }
}

/// A macOS executable built with Cranelift for x86-64 links without text relocations when a
/// function rounds a float. The code generator calls the C library for `floor`, `ceil` and `trunc`
/// where the target lacks the rounding instructions, and such a call must be relative to the
/// instruction, as the linker accepts no absolute address in code.
#[test]
#[cfg(target_os = "macos")]
fn cranelift_x86_64_builds_on_macos_round_floats_without_text_relocations() {
    rounds_floats_on_macos("cranelift");
}

#[test]
#[cfg(target_os = "macos")]
fn direct_x86_64_builds_on_macos_round_floats_without_text_relocations() {
    rounds_floats_on_macos("direct");
}

#[cfg(target_os = "macos")]
fn rounds_floats_on_macos(backend: &str) {
    // x86-64 programs run on an arm64 Mac through Rosetta; without it the build is still checked.
    let rosetta = Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .status()
        .is_ok_and(|s| s.success());
    let dir = TempDir::new(&format!("native-round-floats-{backend}"));
    let program = dir.join("round.jai");

    std::fs::write(
        &program,
        "#import \"Basic\";\n#import \"Math\";\n\
         main :: () {\n    x := 2.75;\n    print(\"% % %\\n\", floor(x), ceil(x), cast(float64) cast(s64) x);\n}\n",
    )
    .unwrap();

    let output = exe_path(&dir, "round");
    let build = jaic!()
        .arg(&program)
        .args([
            "-backend",
            backend,
            "-target",
            "x86_64-apple-macosx",
            "-exe",
        ])
        .arg(&output)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    if cfg!(target_arch = "x86_64") || rosetta {
        let run = if cfg!(target_arch = "x86_64") {
            Command::new(&output).output().unwrap()
        } else {
            Command::new("/usr/bin/arch")
                .args(["-x86_64"])
                .arg(&output)
                .output()
                .unwrap()
        };

        assert_eq!(String::from_utf8_lossy(&run.stdout), "2 3 2\n");
    }
}
