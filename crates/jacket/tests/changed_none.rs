//! `jacket test --changed` with a file no test can be affected by succeeds and says so.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

#[test]
fn a_change_no_test_reads_is_a_success_with_a_note() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let temp = TempDir::new("jacket-changed-none");
    let project = temp.join("project");

    temp.write("project/jacket.toml", "[project]\n");
    temp.write(
        "project/tests/one.jai",
        "#import \"Extensions/Testing\";\n\nholds :: () {\n    expect(true);\n} @test\n",
    );
    temp.write("notes.txt", "nothing reads this\n");

    let out = Command::new(jacket)
        .args([
            "test",
            "--changed",
            "../notes.txt",
            "--junit",
            "report.xml",
            "--no-doc",
        ])
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{said}");
    assert!(said.contains("affect no test"), "{said}");
    assert!(project.join("report.xml").is_file(), "{said}");
}
