//! `-cache_stats` says which imported modules a module cache could not serve, and why
//! (docs/maintainers/compiler/module-cache.md#detection).
use std::path::PathBuf;
use std::process::Command;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cache-stats")
}

/// The lines `jaic -check -cache_stats` prints for the fixture program.
fn stats() -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(fixture().join("main.jai"))
        .args(["-check", "-cache_stats", "-import_dir"])
        .arg(fixture().join("modules"))
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn has(lines: &[String], prefix: &str) -> bool {
    lines.iter().any(|line| line.starts_with(prefix))
}

#[test]
fn a_run_that_only_computes_stays_cached() {
    let lines = stats();

    assert!(has(&lines, "cached Pure_Run "), "{lines:#?}");
}

#[test]
fn a_run_that_asks_the_environment_is_a_host_call() {
    let lines = stats();

    assert!(
        has(&lines, "rerun host-call (getenv) Host_Call "),
        "{lines:#?}"
    );
}

#[test]
fn a_run_that_makes_a_workspace_is_a_compiler_api_use() {
    let lines = stats();

    assert!(
        has(
            &lines,
            "rerun compiler-api (compiler_create_workspace) Compiler_Call "
        ),
        "{lines:#?}"
    );
}

#[test]
fn modules_that_import_each_other_are_a_cycle() {
    let lines = stats();

    assert!(has(&lines, "rerun cycle Cycle_A "), "{lines:#?}");
    assert!(has(&lines, "rerun cycle Cycle_B "), "{lines:#?}");
}

#[test]
fn a_run_inside_another_keeps_its_own_events() {
    let lines = stats();

    assert!(has(&lines, "cached Nested_Run "), "{lines:#?}");
}

fn option_reads() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/option-reads")
}

/// The `reads` line for `Checked` from `jaic -check -cache_stats`.
fn checked_reads() -> String {
    let root = option_reads();
    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(root.join("main.jai"))
        .args(["-check", "-cache_stats", "-import_dir"])
        .arg(root.join("modules"))
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .find(|l| l.starts_with("reads Checked "))
        .expect("Checked reads an option")
        .to_string()
}

/// The LLVM IR of the fixture with `flags`.
fn ir(flags: &[&str]) -> String {
    let root = option_reads();
    let dir = std::env::temp_dir().join(format!("jaic-option-reads-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let ir = dir.join("out.ll");
    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(root.join("main.jai"))
        .args([
            "-serial_parse",
            "-threads",
            "1",
            "-backend",
            "llvm",
            "-import_dir",
        ])
        .arg(root.join("modules"))
        .arg("-output_path")
        .arg(&dir)
        .arg("-emit_ir")
        .arg(&ir)
        .args(flags)
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(ir).unwrap()
}

/// Options mutation test: changing the runtime checks changes what the module lowers to, so
/// the module must have read the options behind them.
#[test]
fn a_module_whose_output_depends_on_an_option_has_read_it() {
    assert_ne!(ir(&[]), ir(&["-no_runtime_checks"]));

    let line = checked_reads();

    for option in ["array_bounds_check", "arithmetic_overflow_check"] {
        assert!(line.contains(option), "{line}");
    }
}

#[test]
fn an_option_the_module_never_reads_is_not_in_its_set() {
    let line = checked_reads();

    for option in ["temporary_storage_size", "stack_trace", "cast_bounds_check"] {
        assert!(!line.contains(option), "{line}");
    }
}

#[test]
fn the_report_ends_with_what_keeping_the_units_would_come_to() {
    let lines = stats();
    let last = lines.last().unwrap();

    assert!(
        last.starts_with("unit cache: ") && last.ends_with(" bytes"),
        "{lines:#?}"
    );
}
