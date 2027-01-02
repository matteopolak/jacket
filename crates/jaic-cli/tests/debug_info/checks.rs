//! A debugger stopped by a failed check shows the procedure at the check's line.
use super::*;

#[test]
fn the_frame_of_a_failed_check_is_at_the_checks_line() {
    need_tools(&["gdb"]);

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-check-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("failed_check.jai"),
            "prog",
            &["-backend", backend],
            None,
            false,
        );
        let mut gdb = toolchain::command("gdb");

        gdb.args([
            "-nx",
            "-batch",
            "-ex",
            "break __jaic_check_stop",
            "-ex",
            "run",
        ])
        .args(["-ex", "bt"])
        .arg(&exe);

        let out = test_support::process::output_within(&mut gdb, LLDB_LIMIT)
            .unwrap_or_else(|| panic!("gdb did not finish in {LLDB_LIMIT:?}"));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let frame = text
            .lines()
            .find(|l| l.starts_with('#') && l.contains(" at ("))
            .unwrap_or_else(|| panic!("{backend}: no frame of `at` in:\n{text}"));

        assert!(frame.ends_with("failed_check.jai:8"), "{backend}:\n{text}");
    }
}
