//! What `jacket test` and `jacket bench` were asked for beyond the run: a job count larger than
//! the tests, a `--junit` report that cannot be written, and a baseline of a run that measured
//! nothing.
use std::path::Path;
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

fn test(project: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("test")
        .args(args)
        .current_dir(project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("JACKET_NO_UPDATE_CHECK", "1")
        .output()
        .expect("start jacket")
}

#[test]
fn a_report_that_cannot_be_written_fails_the_run_and_extra_jobs_start_no_threads() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-test-outputs");

    root.write("jacket.toml", "");
    root.write("tests/a.jai", "one :: () {} @test\n");

    // A thread per job would be more than any system starts.
    let many = test(&root, &["-j", "1000000000"]);

    assert!(many.status.success(), "{many:?}");

    let lost = test(&root, &["--junit", "."]);
    let errors = String::from_utf8_lossy(&lost.stderr);

    assert_eq!(lost.status.code(), Some(2), "{lost:?}");
    assert!(errors.contains("error: cannot write"), "{errors}");
}

#[test]
fn a_run_that_measured_nothing_keeps_the_saved_baseline() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-bench-baseline");
    let save = |body: &str| {
        root.write(
            "benches/a.jai",
            format!("#import \"Basic\";\none :: (b: *Bench) {{ {body} }} @bench\n"),
        );
        Command::new(env!("CARGO_BIN_EXE_jacket"))
            .args([
                "bench",
                "--samples",
                "10",
                "--warmup",
                "1",
                "--measure-ms",
                "5",
            ])
            .args(["--resamples", "100", "--save-baseline", "before"])
            .current_dir(&*root)
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .env("JACKET_NO_UPDATE_CHECK", "1")
            .output()
            .expect("start jacket")
    };

    root.write("jacket.toml", "");

    let good = save("for b black_box(it);");
    let path = root.join("target/keep/bench-baselines/before.json");

    assert!(good.status.success(), "{good:?}");

    let baseline = std::fs::read_to_string(&path).unwrap();
    let failed = save("assert(false);");

    assert_eq!(failed.status.code(), Some(1), "{failed:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);
}

#[test]
fn should_fail_does_not_pass_a_program_that_never_started() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-should-fail-not-started");

    root.write("jacket.toml", "");
    root.write("tests/a.jai", "one :: () {} @test @should_fail\n");
    let run = test(&root, &["--runner", "/no/such/runner"]);

    assert!(!run.status.success(), "{run:?}");
}

#[cfg(unix)]
#[test]
fn accept_does_not_pass_a_golden_that_crashed() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let root = TempDir::new("jacket-accept-crash");

    root.write("jacket.toml", "");
    root.write(
        "tests/a.jai",
        "#import \"POSIX\";\nmain :: () { raise(SIGKILL); }\n\n//= exit 1\n",
    );
    let run = test(&root, &["--accept"]);

    assert!(!run.status.success(), "{run:?}");
}
