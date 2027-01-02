//! A breakpoint on a procedure stops where its parameters are already stored.
use super::*;

#[test]
fn a_breakpoint_on_a_procedure_reads_its_parameters() {
    need_tools(&["gdb"]);

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-entry-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("entry.jai"),
            "prog",
            &["-backend", backend],
            None,
            false,
        );
        let mut gdb = toolchain::command("gdb");

        gdb.args(["-nx", "-batch", "-ex", "break shown", "-ex", "run"])
            .args(["-ex", "print number"])
            .arg(&exe);

        let out = test_support::process::output_within(&mut gdb, LLDB_LIMIT)
            .unwrap_or_else(|| panic!("gdb did not finish in {LLDB_LIMIT:?}"));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();

        assert!(text.contains("$1 = 11"), "{backend}:\n{text}");
    }
}
