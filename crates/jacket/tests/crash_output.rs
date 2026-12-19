//! A test program killed by a signal: `jacket test` shows the tail of its output and the crash
//! handler's report, so a crash can be read from a CI log alone.
#![cfg(unix)]
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

const PROGRAM: &str = r#"#import "Basic";
libc :: #system_library "libc";
raise :: (signal: s32) -> s32 #foreign libc;
main :: () {
    for 1..100 print("line %\n", it);
    raise(11);
}
"#;

#[test]
fn golden_killed_by_a_signal_shows_output_and_native_stack() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));

    let project = TempDir::new("jacket-crash-golden");
    let tests = project.join("tests");

    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    // Expected output makes it a golden test: built and run alone.
    std::fs::write(tests.join("boom.jai"), format!("{PROGRAM}\n//= stdout\n")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("test")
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
    assert!(text.contains("killed by signal 11"), "{text}");
    assert!(text.contains("[36 earlier lines omitted]"), "{text}");
    assert!(text.contains("line 100"), "{text}");
    assert!(text.contains("crash signal 11 at 0x"), "{text}");
    assert!(text.contains("native stack:"), "{text}");
}

/// A fault on the first instruction after a call, in a function the optimizer folded into `main`.
const FAULT_AFTER_CALL: &str = r#"#import "Basic";
pointer :: (x: int) -> *int { if x > 100 return null; return xx 0x4270000042580000; }
read :: (x: int) -> int { return pointer(x).*; }
main :: () {
    print("start\n");
    print("%\n", read(5));
}
"#;

#[test]
fn the_native_stack_lists_the_faulting_frame_once() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));

    let project = TempDir::new("jacket-crash-frames");
    let tests = project.join("tests");

    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    std::fs::write(
        tests.join("fault.jai"),
        format!("{FAULT_AFTER_CALL}\n//= stdout\n"),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "--profile", "release"])
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // The address column of each frame line: `0   program  0x1000 symbol + 8`.
    let stack: Vec<&str> = text
        .lines()
        .skip_while(|line| !line.contains("native stack:"))
        .skip(1)
        .filter_map(|line| line.split_whitespace().nth(2))
        .collect();

    assert!(text.contains("crash signal 11 at 0x"), "{text}");
    assert!(!stack.is_empty(), "{text}");

    for pair in stack.windows(2) {
        assert_ne!(
            pair[0], pair[1],
            "a frame is listed twice in a row:\n{text}"
        );
    }
}
