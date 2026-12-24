//! The listing `jacket test` keeps between runs is dropped when a file that compile-time code
//! read changes or appears: the tests can be generated from it.
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

use test_support::{TempDir, toolchain};

const TESTS: &str = r#"#import "Basic";
#import "File";
#import "Extensions/Testing";

#insert #run -> string {
    cases, found := read_entire_file(tprint("%/cases.txt", #filepath), log_errors = false);
    if found return copy_string(cases);
    return "";
};

base :: (t: *Test) {} @test
"#;

#[test]
fn a_file_compile_time_code_read_is_part_of_the_listing() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let project = TempDir::new("jacket-list-compile-read");

    // Written long before the listing: a file changed just now is never trusted.
    let write = |name: &str, text: &str| {
        project.write(name, text);
        std::fs::File::options()
            .write(true)
            .open(project.join(name))
            .and_then(|file| file.set_modified(SystemTime::now() - Duration::from_secs(60)))
            .unwrap();
    };
    let list = || {
        let out = Command::new(jacket)
            .args(["test", "--list"])
            .current_dir(project.path())
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| line.strip_suffix(": test"))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };

    write("jacket.toml", "[project]\n");
    write("tests/cases.jai", TESTS);
    assert_eq!(list(), ["base"]);

    write("tests/cases.txt", "added :: (t: *Test) {} @test");
    assert_eq!(list(), ["base", "added"]);

    write("tests/cases.txt", "changed :: (t: *Test) {} @test");
    assert_eq!(list(), ["base", "changed"]);
}
