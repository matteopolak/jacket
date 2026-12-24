//! Ours: under `--interp` a unit test runs in the folder of its test root, as when the program is
//! built.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

#[test]
fn a_test_reads_a_file_by_a_path_relative_to_its_folder() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let project = TempDir::new("jacket-interp-working-directory");

    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::create_dir_all(project.join("tests")).unwrap();
    std::fs::write(project.join("data.txt"), "data\n").unwrap();
    std::fs::write(
        project.join("tests/unit.jai"),
        "#import \"File_Utilities\";\n\
         #import \"Extensions/Testing\";\n\
         reads :: () { expect(file_exists(\"data.txt\")); } @test\n",
    )
    .unwrap();

    for mode in [&["test"][..], &["test", "--interp"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
            .args(mode)
            .current_dir(&*project)
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .output()
            .expect("start jacket");

        assert!(
            out.status.success(),
            "{mode:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
