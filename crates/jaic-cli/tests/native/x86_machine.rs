//! The x86-64 `#asm` machine instructions (`pause`, fences, prefetch, `rdtsc`, `rdtscp`, `rdrand`,
//! `rdseed` and, on Linux, `syscall`) in native programs, which run on an x86-64 host
//! (`tests/compiler/semantics/x86-machine-run.jai`).
#[cfg(target_arch = "x86_64")]
#[test]
fn x86_machine_instructions_run_in_cranelift_builds() {
    x86_machine_instructions_run(&[("cranelift", "run-cranelift"), ("llvm", "run-llvm")]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[cfg(target_arch = "x86_64")]
#[test]
fn x86_machine_instructions_run_in_direct_builds() {
    x86_machine_instructions_run(&[("direct", "run-direct")]);
}

/// Builds the program with each `(backend, name)` and runs it.
#[cfg(target_arch = "x86_64")]
fn x86_machine_instructions_run(builds: &[(&str, &str)]) {
    use std::process::Command;

    use test_support::TempDir;

    use super::{exe_path, jaic, repo_root};

    let dir = TempDir::new(&format!("native-x86-machine-{}", builds[0].0));
    let source = repo_root().join("tests/compiler/semantics/x86-machine-run.jai");

    for &(backend, name) in builds {
        // Cranelift builds for Linux and macOS, and for x86-64 Windows.
        let exe = exe_path(&dir, name);
        let build = jaic!()
            .env("JAIC_PROGRESS", "plain")
            .args(["-backend", backend])
            .arg(&source)
            .arg("-exe")
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&build.stderr);

        assert!(build.status.success(), "{backend}: {stderr}");

        if backend != "llvm" {
            let codegen = stderr
                .lines()
                .find(|line| line.trim_start().starts_with("codegen"))
                .unwrap_or_default();
            // Cranelift leaves `#asm` blocks to LLVM, and says so.
            let expected = if backend == "cranelift" {
                stderr.contains("fallback: Cranelift does not support an `#asm` block")
            } else {
                codegen.contains(backend) && !stderr.contains("fallback")
            };

            assert!(expected, "{backend}: {stderr}");
        }

        let run = Command::new(&exe).output().unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);

        assert_eq!(
            run.status.code(),
            Some(0),
            "{backend}: the exit code is the first failed check: {stdout}"
        );
        assert!(stdout.ends_with("x86 machine ok\n"), "{backend}: {stdout}");
    }
}
