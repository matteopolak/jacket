//! A `#run` built for another OS calls that OS's C library or system API, and the compiler
//! answers each family of calls over this machine: files, clocks, threads, locks, processes
//! and signals. A whole program interpreted for another system (`-interp -os`) gets the same
//! answers. One program per family, run both ways for every target it covers.
use std::path::PathBuf;

use test_support::TempDir;
use test_support::process::run;

fn run_for(fixture: &str, targets: &[&str]) {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/target-runs")
        .join(fixture);

    // Compile-time code writes beside its source file, so each run gets a copy of its own.
    let directory = TempDir::new("target-run");
    let copy = directory.join(fixture);

    std::fs::copy(source, &copy).expect("copying the program");

    for os in targets {
        run(test_support::jaic!().arg(&copy).args(["-check", "-os", os]));

        // A Windows program needs a Windows machine to start on.
        if *os == "windows" {
            continue;
        }

        for cpu in ["x64", "arm64"] {
            run(test_support::jaic!()
                .arg(&copy)
                .args(["-interp", "-os", os, "-cpu", cpu])
                .current_dir(&*directory));
        }
    }
}

/// The thread scheduler answers these, so every host runs them.
#[test]
fn threads_and_semaphores() {
    run_for("threads.jai", &["linux", "macos", "android", "windows"]);
}

#[test]
fn posix_synchronisation() {
    run_for("sync.jai", &["linux", "macos", "android"]);
}

/// The machine's own processors, whichever way the target's system names them.
#[test]
fn processor_counts() {
    run_for("processors.jai", &["linux", "macos", "android", "windows"]);
}

/// A sleep that runs to its end leaves the time remaining alone, whoever answers it.
#[test]
fn a_finished_sleep() {
    run_for("sleep-remaining.jai", &["linux", "macos", "android"]);
}

/// A mapping of no bytes fails with `EINVAL`, whoever answers it.
#[test]
fn a_refused_mapping() {
    run_for("memory-refused.jai", &["linux", "macos", "android"]);
}

/// A Windows host answers only part of a POSIX target's calls, so these run on Linux and macOS.
#[cfg(unix)]
mod posix {
    use super::*;

    const TARGETS: &[&str] = &["linux", "macos", "android"];

    #[test]
    fn files() {
        run_for("files.jai", TARGETS);
    }

    /// Android's library has no such variables.
    #[test]
    fn standard_streams() {
        run_for("streams.jai", &["linux", "macos"]);
    }

    #[test]
    fn mapped_memory() {
        run_for("memory.jai", TARGETS);
    }

    #[test]
    fn clocks() {
        run_for("time.jai", TARGETS);
    }

    #[test]
    fn processes() {
        run_for("process.jai", TARGETS);
    }

    #[test]
    fn signals_and_descriptors() {
        run_for("signals.jai", TARGETS);
    }

    /// A Windows program's local time is this machine's, here three hours east of UTC.
    #[test]
    fn a_windows_targets_local_time() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/target-runs/windows-local-time.jai");

        run(test_support::jaic!()
            .arg(fixture)
            .args(["-check", "-os", "windows"])
            .env("TZ", "EAT-3"));
    }

    #[test]
    fn a_windows_targets_environment() {
        use std::os::unix::ffi::OsStrExt;

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/target-runs/windows-environment.jai");

        run(test_support::jaic!()
            .arg(fixture)
            .args(["-check", "-os", "windows"])
            .env("BYTES_VALUE", std::ffi::OsStr::from_bytes(b"a\xff")));
    }

    #[test]
    fn a_windows_target_on_another_host() {
        for fixture in ["files.jai", "threads.jai"] {
            run_for(fixture, &["windows"]);
        }
    }
}

#[test]
fn windows_system_calls() {
    run_for("windows.jai", &["windows"]);
}

#[test]
fn windows_file_and_text_calls() {
    run_for("windows-files.jai", &["windows"]);
}

/// The thread scheduler answers these, so every host runs them.
#[test]
fn windows_locks_and_named_objects() {
    run_for("windows-sync.jai", &["windows"]);
}
