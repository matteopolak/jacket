//! Isolated host values survive source checking and actual target execution.
use std::{path::PathBuf, process::Command};

use test_support::process::success_silent as success;
use test_support::{TempDir, toolchain};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/host-runs/host-result-transfer.jai")
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads fields of the host's own PE/ELF file format"
)]
#[cfg(feature = "llvm")]
#[test]
fn workspace_host_clock_produces_a_linux_x64_object() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/host-runs");
    let directory = TempDir::new("host-clock-object");

    success(
        test_support::jaic!()
            .arg(tests.join("host-clock-workspace.jai"))
            .arg("-")
            .arg(&directory)
            .arg(
                tests
                    .join("isolated-host-clock-result.jai")
                    .canonicalize()
                    .unwrap(),
            ),
    );
    let object = std::fs::read(directory.join("host-clock-target")).unwrap();

    assert_eq!(&object[..4], b"\x7fELF");
    assert_eq!(object[4], 2, "64-bit object");
    assert_eq!(
        u16::from_le_bytes([object[16], object[17]]),
        1,
        "relocatable object"
    );
    assert_eq!(
        u16::from_le_bytes([object[18], object[19]]),
        62,
        "x86-64 target"
    );
}

#[test]
fn compile_time_code_reads_a_clock_for_every_target_os() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/host-runs/cross-target-compile-time-clock.jai");

    for os in ["linux", "macos", "windows"] {
        success(
            test_support::jaic!()
                .arg(&source)
                .args(["-check", "-os", os, "-cpu", "x64"]),
        );
    }
}

/// A plain `#run` of a cross build asks for the time and memory, and the standard library's
/// embedded files are read with `#run,host`: both check from every machine for every target.
#[test]
fn a_cross_build_checks_from_any_machine() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/host-runs");

    // GetRect draws with GL, which Android lacks.
    let cases: [(&str, &[&str]); 2] = [
        (
            "cross-target-compile-time-host-calls.jai",
            &["linux", "macos", "windows", "android"],
        ),
        ("cross-target-ui-assets.jai", &["linux", "macos", "windows"]),
    ];

    for (source, systems) in cases {
        for os in systems {
            success(
                test_support::jaic!()
                    .arg(tests.join(source))
                    .args(["-check", "-os", os]),
            );
        }
    }
}

/// Targets that differ from the machine running the tests, so the host twin is in play.
fn foreign_targets() -> Vec<(&'static str, &'static str)> {
    let host_os = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };
    let host_cpu = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    let mut targets = Vec::new();

    for os in ["linux", "windows"] {
        for cpu in ["x64", "arm64"] {
            if (os, cpu) != (host_os, host_cpu) {
                targets.push((os, cpu));
            }
        }
    }

    targets
}

fn check_for_foreign_targets(file: &std::path::Path) {
    for (os, cpu) in foreign_targets() {
        success(
            test_support::jaic!()
                .arg(file)
                .args(["-check", "-os", os, "-cpu", cpu]),
        );
    }
}

fn host_run_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/host-runs")
        .join(name)
}

#[test]
fn a_host_run_sees_the_host_when_cross_compiling() {
    check_for_foreign_targets(&host_run_fixture("cross-target-compile-time-host.jai"));
}

#[test]
fn a_host_run_is_written_in_a_struct_a_using_block_inserted_text_or_a_macro() {
    check_for_foreign_targets(&host_run_fixture(
        "cross-target-compile-time-host-scopes.jai",
    ));
}

/// The host compiler sees the file, so a name that the struct around a run declares is refused
/// there, not answered with the file's declaration of the same name.
#[test]
fn a_host_run_does_not_read_the_files_declaration_for_a_structs_own() {
    let dir = test_support::TempDir::new("host-run-shadowed-name");
    let source = "N :: 1;\nsame :: (n: int) -> int { return n; }\n\
                  S :: struct { N :: 2; M :: #run,host same(N); }\n\
                  main :: () { x := S.M; }\n";

    std::fs::write(dir.join("t.jai"), source).unwrap();
    let os = if cfg!(windows) {
        "linux"
    } else {
        "windows"
    };
    let output = test_support::jaic!()
        .args(["-check", "-os", os, "t.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains("run-host-unsupported"), "{stderr}");
}

#[test]
fn results_of_a_run_convert_to_the_target_program() {
    check_for_foreign_targets(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/compiler/regressions/compile-time-host-results.jai"),
    );
}

#[test]
fn build_programs_start_processes_and_drive_workspaces_when_cross_compiling() {
    check_for_foreign_targets(&host_run_fixture("cross-target-metaprogram.jai"));
}

#[test]
fn a_result_with_a_host_dependent_layout_is_rejected() {
    // Windows is the target whose `Odd` layout differs; a Windows host checks for Linux instead,
    // where the layouts agree, so the test only applies elsewhere.
    if std::env::consts::OS == "windows" {
        return;
    }

    let output = test_support::jaic!()
        .arg(host_run_fixture("cross-target-layout-mismatch.jai"))
        .args(["-check", "-os", "windows", "-cpu", "x64"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains("different layout"), "{stderr}");
}

#[test]
fn host_values_runs_in_the_interpreter() {
    success(test_support::jaic!().arg(fixture()).arg("-interp"));
}

#[cfg(feature = "llvm")]
#[test]
fn host_values_runs_native_at_o0_and_o2() {
    let dir = TempDir::new("host-values-native");

    for opt in ["-O0", "-O2"] {
        let exe = dir.join(format!("host{opt}"));

        success(
            test_support::jaic!()
                .arg(fixture())
                .args([opt, "-exe"])
                .arg(&exe),
        );
        success(&mut Command::new(exe));
    }
}

#[cfg(feature = "llvm")]
#[test]
fn host_values_runs_as_a_real_wasi_command() {
    if !toolchain::require_all(&["node"]) {
        return;
    }

    let dir = TempDir::new("host-values-wasi");
    let module = dir.join("host.wasm");

    success(
        test_support::jaic!()
            .arg(fixture())
            .args(["-os", "wasm", "-exe"])
            .arg(&module),
    );
    let runner = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/browser/run_foundations_wasm.ts");

    success(toolchain::command("node").arg(runner).arg(module));
}

/// Targets the interpreter can run `main` for from this machine while the build is a cross
/// build (Windows programs call foreign procedures the host does not have).
fn interpretable_foreign_targets() -> Vec<(&'static str, &'static str)> {
    let host_os = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };
    let host_cpu = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    let mut targets = Vec::new();

    for os in ["linux", "macos"] {
        for cpu in ["x64", "arm64"] {
            if (os, cpu) != (host_os, host_cpu) {
                targets.push((os, cpu));
            }
        }
    }

    targets
}

/// Run `main` of a fixture in the interpreter for every foreign target. The program reads what
/// the target compiler holds, so state that compile-time code left only in the host twin shows.
fn interpret_for_foreign_targets(name: &str) {
    for (os, cpu) in interpretable_foreign_targets() {
        let output = test_support::jaic!()
            .arg(host_run_fixture(name))
            .args(["-interp", "-os", os, "-cpu", cpu])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{name} for {os} {cpu}: {stderr}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n", "{name}");
    }
}

#[test]
fn a_no_reset_global_written_by_a_run_reaches_the_cross_built_program() {
    interpret_for_foreign_targets("cross-target-no-reset-global.jai");
}

#[test]
fn global_data_registered_by_a_run_reaches_the_cross_built_program() {
    interpret_for_foreign_targets("cross-target-global-data.jai");
}

#[test]
fn type_info_flags_set_by_a_run_reach_the_cross_built_program() {
    interpret_for_foreign_targets("cross-target-type-info-flags.jai");
}

#[test]
fn type_descriptors_in_a_run_result_are_the_targets_own() {
    interpret_for_foreign_targets("cross-target-type-info-result.jai");
}

#[test]
fn a_host_run_reads_the_hosts_files_and_processor_for_every_target() {
    // The compiler runs with the program's directory as its working directory, so the program is
    // copied next to the directories it makes.
    let original = host_run_fixture("cross-target-compile-time-files.jai");
    let directory = TempDir::new("cross-target-files");
    let source = directory.join("files.jai");

    for (os, cpu) in foreign_targets() {
        std::fs::copy(&original, &source).unwrap();
        success(
            test_support::jaic!()
                .arg(&source)
                .args(["-check", "-os", os, "-cpu", cpu])
                .current_dir(&directory),
        );
        assert!(directory.join("cross-target-files/a/b").is_dir());
    }
}

#[test]
fn a_host_run_may_be_the_first_to_use_a_modules_code_value() {
    let directory = TempDir::new("cross-target-module-code");
    let source = directory.join("main.jai");
    let (os, cpu) = foreign_targets()[0];
    let check = |run: &str| {
        let text = format!("#import \"Lazy\";\n#run,host {{ {run} }}\nmain :: () {{}}\n");

        std::fs::write(&source, text).unwrap();
        test_support::jaic!()
            .arg(&source)
            .args(["-check", "-no_color", "-os", os, "-cpu", cpu])
            .arg("-import_dir")
            .arg(&directory)
            .output()
            .unwrap()
    };

    std::fs::write(
        directory.join("Lazy.jai"),
        "ANSWER :: #insert TEXT;\nTEXT :: #code 40 + 2;\n",
    )
    .unwrap();

    let modules = check("x: [ANSWER] int;");

    assert!(
        modules.status.success(),
        "{}",
        String::from_utf8_lossy(&modules.stderr)
    );

    let own = check("c := #code 40 + 2;");

    assert!(String::from_utf8_lossy(&own.stderr).contains("run-host-unsupported"));
}

#[test]
fn compile_time_code_in_a_target_only_file_loads_no_target_libraries() {
    // The fixture loads a file per OS; each declares a library no machine has and runs code
    // that allocates, which loads no native libraries of its own.
    for (os, cpu) in foreign_targets() {
        success(
            test_support::jaic!()
                .arg(host_run_fixture("cross-target-only-files/main.jai"))
                .args(["-check", "-os", os, "-cpu", cpu]),
        );
    }
}

// The fixture calls `sysconf`, which only a Unix host's C library has.
#[cfg(unix)]
#[test]
fn compile_time_code_asks_the_hosts_c_library_with_the_targets_constants() {
    // `get_number_of_processors` calls `sysconf` with the target's `_SC_NPROCESSORS_ONLN`, a
    // different number on Linux and on macOS.
    for (os, cpu) in foreign_targets() {
        if os == "linux" {
            success(
                test_support::jaic!()
                    .arg(host_run_fixture("cross-target-only-sysconf.jai"))
                    .args(["-check", "-os", os, "-cpu", cpu]),
            );
        }
    }
}

#[test]
fn a_run_uses_a_member_only_the_target_exports() {
    // `Check` exports its porting checks on Windows only.
    let output = test_support::jaic!()
        .arg(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/compiler/rejections/check-array.jai"),
        )
        .args(["-check", "-os", "windows", "-cpu", "x64"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        stderr.contains("fixed array used as a pointer in assignment"),
        "{stderr}"
    );
}

#[test]
fn a_target_only_foreign_procedure_is_unavailable_at_compile_time() {
    for (os, cpu) in foreign_targets() {
        let output = test_support::jaic!()
            .arg(host_run_fixture("cross-target-only-files/call.jai"))
            .args(["-check", "-os", os, "-cpu", cpu])
            .output()
            .unwrap();

        assert!(!output.status.success(), "{os} {cpu}");
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(
            stderr.contains("foreign procedure `target_only_call` is not available here"),
            "{os} {cpu}: {stderr}"
        );
    }
}

/// The library behind `File_Watcher` on macOS is built on Macs only: a plain `#run` elsewhere
/// says so and names `#run,host`, which watches with this machine's own `File_Watcher`.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_watch_in_a_run_built_for_macos_points_to_run_host() {
    let directory = TempDir::new("host-watch");
    let check = |run: &str| {
        std::fs::write(
            directory.join("watch.jai"),
            format!(
                "#import \"Basic\";\n#import \"File_Watcher\";\n\
                 changed :: (w: *File_Watcher(void), c: *File_Change, d: *void) {{}}\n\
                 {run} {{\n    w: File_Watcher(void);\n    assert(init(*w, changed));\n    \
                 assert(add_directories(*w, \".\"));\n    deinit(*w);\n}}\nmain :: () {{}}\n"
            ),
        )
        .unwrap();

        test_support::jaic!()
            .args(["-check", "watch.jai", "-os", "macos"])
            .current_dir(directory.path())
            .output()
            .unwrap()
    };
    let plain = check("#run");
    let stderr = String::from_utf8_lossy(&plain.stderr);

    assert!(!plain.status.success(), "{stderr}");
    assert!(
        stderr.contains("`File_Watcher` for macOS uses a library that only a Mac has")
            && stderr.contains("`#run,host`")
            && !stderr.contains("just build"),
        "{stderr}"
    );

    let host = check("#run,host");

    assert!(
        host.status.success(),
        "{}",
        String::from_utf8_lossy(&host.stderr)
    );
}

#[cfg(unix)]
#[test]
fn starting_a_windows_process_is_unavailable_at_compile_time_elsewhere() {
    let output = test_support::jaic!()
        .arg(host_run_fixture("cross-target-windows-process.jai"))
        .args(["-check", "-os", "windows", "-cpu", "x64"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success());
    assert!(
        stderr.contains("foreign procedure `CreateProcessW` is not available here"),
        "{stderr}"
    );
}

/// An unknown name in code the host compiler checked for a cross build is reported with its
/// suggestion, not looked up in the target compiler's scopes.
#[test]
fn an_error_from_the_host_compiler_is_reported_when_cross_compiling() {
    let dir = test_support::TempDir::new("host-run-unknown-name");
    let source =
        "#run,host {\n    #import \"Basic\";\n    print(\"x\");\n    { if missing() {} }\n}\n";

    std::fs::write(dir.join("t.jai"), source).unwrap();
    let os = if cfg!(windows) {
        "linux"
    } else {
        "windows"
    };
    let output = test_support::jaic!()
        .args(["-check", "-os", os, "t.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains("unknown identifier `missing`"), "{stderr}");
    assert!(!stderr.contains("internal"), "{stderr}");
}
