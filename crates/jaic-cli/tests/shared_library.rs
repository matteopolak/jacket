//! `-shared` writes a shared library: a program with no `main`, whose `#program_export`
//! procedures a loader finds (an Android app is one).
use std::process::Command;

use test_support::TempDir;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

#[test]
fn shared_writes_a_library_that_needs_no_main() {
    let dir = TempDir::new("shared-library");
    let source = dir.path().join("answer.jai");

    std::fs::write(
        &source,
        "#program_export \"answer_to_everything\"\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();

    let built = Command::new(JAIC)
        .args(["-shared", "-exe", "libanswer.so"])
        .arg(&source)
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let bytes = std::fs::read(dir.path().join("libanswer.so")).unwrap();

    // A library in the host's own format, exporting the name in its symbol table.
    let magic: &[u8] = if cfg!(target_os = "macos") {
        b"\xcf\xfa\xed\xfe"
    } else if cfg!(windows) {
        b"MZ"
    } else {
        b"\x7fELF"
    };

    assert_eq!(&bytes[..magic.len()], magic);
    assert!(
        bytes
            .windows(b"answer_to_everything".len())
            .any(|w| w == b"answer_to_everything")
    );
}

#[test]
fn shared_keeps_the_exports_of_an_imported_module_nothing_names() {
    let dir = TempDir::new("shared-library-module");
    let module = dir.path().join("modules/Answers");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(
        module.join("module.jai"),
        "#scope_file\n#program_export \"answer_from_a_module\"\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();

    let source = dir.path().join("app.jai");

    std::fs::write(&source, "#import \"Answers\";\n").unwrap();

    let built = Command::new(JAIC)
        .args(["-shared", "-exe", "libapp.so", "-import_dir"])
        .arg(dir.path().join("modules"))
        .arg(&source)
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let bytes = std::fs::read(dir.path().join("libapp.so")).unwrap();

    assert!(
        bytes
            .windows(b"answer_from_a_module".len())
            .any(|w| w == b"answer_from_a_module")
    );
}

#[test]
fn without_shared_the_same_program_has_no_main() {
    let dir = TempDir::new("no-shared-library");
    let source = dir.path().join("answer.jai");

    std::fs::write(
        &source,
        "#program_export \"answer_to_everything\"\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();

    let built = Command::new(JAIC)
        .arg(&source)
        .current_dir(dir.path())
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(stderr.contains("no `main`"), "{stderr}");
}
