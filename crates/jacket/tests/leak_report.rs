//! A leak found by the test framework's allocator tracking is reported at the line in the test that asked for the memory,
//! not at the allocator or the library code between the two.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

const PROGRAM: &str = r#"#import "Basic";
#import "String";
#import "Extensions/Testing";

joins_and_forgets :: () {
    parts := string.["one", "two", "three"];
    text := join(..parts, ", ");
} @test

allocates_and_forgets :: () {
    alloc(32);
} @test

grows_an_array_and_forgets :: () {
    items: [..] int;
    array_add(*items, 1);
} @test

forgets_on_six_lines :: () {
    alloc(1);
    alloc(2);
    alloc(3);
    alloc(4);
    alloc(5);
    alloc(6);
} @test
"#;

/// What `jacket test -q` must show for the first three tests. The line after each "made here" is the source line.
const GOLDEN: &str = include_str!("golden/leak_report.txt");

#[test]
fn golden_a_leak_is_reported_where_the_test_allocated() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));

    let project = TempDir::new("jacket-leak-golden");
    let tests = project.join("tests");

    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::write(tests.join("leaks.jai"), PROGRAM).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "-q"])
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(!out.status.success(), "{text}");
    assert!(!text.contains("tracking.jai"), "{text}");

    // A Windows checkout ends the golden file's lines with CRLF.
    let golden = GOLDEN.replace("\r\n", "\n");

    for block in golden.split("\n\n").filter(|block| !block.is_empty()) {
        assert!(text.contains(block), "missing:\n{block}\n\nin:\n{text}");
    }

    // The leaks of one test follow the lines that made them, not the addresses they got.
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.ends_with("made here in forgets_on_six_lines"))
        .map(|line| line.trim_start().split(" in ").next().unwrap_or(line))
        .collect();

    assert_eq!(
        lines,
        [
            "leaked 1 bytes",
            "leaked 2 bytes",
            "leaked 3 bytes",
            "leaked 4 bytes",
            "leaked 5 bytes",
            "leaked 6 bytes",
        ],
        "{text}"
    );
}
