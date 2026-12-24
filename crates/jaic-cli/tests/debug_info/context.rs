//! The hidden `context` parameter is a variable named `context` in every procedure that takes
//! one, and it is the running context: inside `push_context` it is the pushed one.
use super::*;

#[test]
#[cfg(target_os = "linux")]
fn gdb_reads_the_running_context() {
    need_tools(&["gdb"]);

    for backend in ["llvm", "cranelift", "direct"] {
        let dir = TempDir::new(&format!("debug-info-context-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("context.jai"),
            "prog",
            &["-backend", backend],
            None,
            false,
        );
        let mut gdb = toolchain::command("gdb");

        gdb.args(["-nx", "-batch"]);

        for line in [12, 14, 18] {
            gdb.args(["-ex", &format!("break context.jai:{line}")]);
        }

        // In the pushed context, after it, and in a procedure that never reads the context.
        for command in ["run", "continue", "continue"] {
            gdb.args(["-ex", command, "-ex", "print context.depth"]);
        }

        let out = test_support::process::output_within(gdb.arg(&exe), LLDB_LIMIT)
            .unwrap_or_else(|| panic!("gdb did not finish in {LLDB_LIMIT:?}"));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let printed: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with('$'))
            .filter_map(|l| l.split(" = ").nth(1))
            .collect();

        assert_eq!(printed, ["2", "5", "5"], "{backend}:\n{text}");
    }
}
