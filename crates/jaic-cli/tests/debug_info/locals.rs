//! A local is shown from its declaration on, a macro's parameters and locals while its body
//! runs, and the `it` and `it_index` of a `for` over a type's own `for_expansion`.
use super::*;

#[test]
#[cfg(target_os = "linux")]
fn gdb_shows_the_locals_that_exist() {
    need_tools(&["gdb"]);

    for backend in ["llvm", "cranelift", "direct"] {
        let dir = TempDir::new(&format!("debug-info-locals-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("locals.jai"),
            "prog",
            &["-backend", backend],
            None,
            false,
        );
        // In the macro, before `late` is declared, after it, in the loop and after all.
        let stops = [
            (
                18,
                &["value", "factor", "wide", "early", "late", "pair"][..],
                &[][..],
            ),
            (24, &["early"], &["late", "pair", "wide"]),
            (26, &["early", "late"], &["pair"]),
            (
                29,
                &["early", "late", "pair", "it", "it_index"],
                &["wide", "value"],
            ),
            (
                31,
                &["early", "late", "pair"],
                &["wide", "value", "factor", "it"],
            ),
        ];

        for (line, shown, hidden) in stops {
            let mut gdb = toolchain::command("gdb");

            gdb.args(["-nx", "-batch", "-ex", &format!("break locals.jai:{line}")]);
            gdb.args(["-ex", "run", "-ex", "info locals"]);

            let out = test_support::process::output_within(gdb.arg(&exe), LLDB_LIMIT)
                .unwrap_or_else(|| panic!("gdb did not finish in {LLDB_LIMIT:?}"));
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let names: Vec<&str> = text
                .lines()
                .filter_map(|l| l.split_once(" = "))
                .map(|l| l.0)
                .collect();

            for name in shown {
                assert!(
                    names.contains(name),
                    "{backend}:{line} lacks {name}:\n{text}"
                );
            }

            for name in hidden {
                assert!(
                    !names.contains(name),
                    "{backend}:{line} shows {name}:\n{text}"
                );
            }
        }
    }
}
