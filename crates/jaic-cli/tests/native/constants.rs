//! Ours: a program built with the Cranelift code generator reads its constants, and the startup code reads the runtime
//! configuration the object holds, and it runs: the constants share one data object, and a function
//! reaches each through a relocation whose addend the linker must apply.
use std::process::Command;

use test_support::TempDir;

use super::{cranelift_builds_here, exe_path, jaic};

#[test]
fn a_cranelift_build_reads_its_constants_and_runtime_configuration() {
    if !cranelift_builds_here() {
        return;
    }

    let dir = TempDir::new("native-constants");
    let program = dir.join("constants.jai");

    std::fs::write(
        &program,
        "#import \"Basic\";\nmain :: () {\n    print(\"%, %\\n\", \"first constant\", \"second constant\");\n    exit(0);\n}\n",
    )
    .unwrap();

    let exe = exe_path(&dir, "constants");
    let build = jaic()
        .arg(&program)
        .args(["-backend", "cranelift", "-exe"])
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

/// A Linux executable and a shared library built with Cranelift carry no text relocations, which
/// a position independent link has no room for: every reference to the object's own constants is
/// relative to the instruction.
#[test]
#[cfg(target_os = "linux")]
fn cranelift_builds_on_linux_have_no_text_relocations() {
    let Ok(readelf) = Command::new("readelf").arg("--version").output() else {
        return;
    };

    assert!(readelf.status.success());

    let dir = TempDir::new("native-textrel");
    let program = dir.join("textrel.jai");

    std::fs::write(
        &program,
        "#import \"Basic\";\nmain :: () { print(\"%\\n\", \"a constant\"); }\nexported :: () -> string #program_export { return \"another constant\"; }\n",
    )
    .unwrap();

    for (name, flag) in [("textrel", None), ("libtextrel.so", Some("-shared"))] {
        let output = dir.join(name);
        let mut build = jaic();

        build
            .arg(&program)
            .args(["-backend", "cranelift", "-exe"])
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
