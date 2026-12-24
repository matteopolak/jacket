//! Ours: under `--interp`, a test that does not compile is one compile error, as when the
//! program is built, not a failure of every test.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

#[test]
fn a_type_error_in_a_test_body_is_reported_once() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let project = TempDir::new("jacket-interp-compile-errors");

    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(
        project.join("tests/unit.jai"),
        "#import \"Extensions/Testing\";\n\
         good :: () { expect(true); } @test\n\
         bad :: () { x: int = \"text\"; } @test\n",
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "--interp"])
        .current_dir(&*project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(text.contains("do not compile"), "{text}");
    assert_eq!(text.matches("type-mismatch").count(), 1, "{text}");
    assert!(!text.contains("before any test started"), "{text}");
}
