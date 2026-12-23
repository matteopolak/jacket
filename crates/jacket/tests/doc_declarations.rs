//! A doc example that only declares something is checked whole, also when `jacket test` builds it
//! together with others: a mistake in a procedure or struct nothing calls is still reported.
// Ours: in a program built from several examples each one is a module, whose unused declarations
// a build leaves unchecked.
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use test_support::{TempDir, process, toolchain};

const LIBRARY: &str = "\
// Adds.
//
// ```jai
// helper :: () { missing_in_a_procedure; }
// main :: () {}
// ```
add :: (a: int, b: int) -> int { return a + b; }

// Doubles.
//
// ```jai
// S :: struct { x: Missing_Member_Type; }
// ```
double :: (a: int) -> int { return a * 2; }

// Halves.
//
// ```jai
// assert(halve(4) == 2);
// ```
halve :: (a: int) -> int { return a / 2; }
";

#[test]
fn a_broken_declaration_nothing_calls_fails_its_example() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let project = TempDir::new("jacket-doc-declarations");

    std::fs::create_dir_all(project.join("Lib")).unwrap();
    std::fs::write(project.join("Lib/module.jai"), LIBRARY).unwrap();

    for extra in [&[][..], &["--check-only"]] {
        let output = process::output_within(
            Command::new(env!("CARGO_BIN_EXE_jacket"))
                .arg("test")
                .args(extra)
                .current_dir(project.join("Lib"))
                .env("JAIC_STDLIB", test_support::repo::stdlib()),
            Duration::from_secs(120),
        )
        .expect("`jacket test` did not finish");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        assert_eq!(output.status.code(), Some(1), "{extra:?}\n{text}");

        for name in ["missing_in_a_procedure", "Missing_Member_Type"] {
            assert!(text.contains(name), "{extra:?}: {name}\n{text}");
        }
    }
}
