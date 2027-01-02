//! The result type of each procedure, which a debugger needs to print what one returns.
use super::*;

/// The `DW_AT_type` of the subprogram named `name`, as `llvm-dwarfdump` spells it.
fn result_of(info: &str, name: &str) -> Option<String> {
    // A subprogram's own attributes end at the first blank line, before its children.
    let own = info
        .split("DW_TAG_subprogram")
        .skip(1)
        .map(|entry| entry.split("\n\n").next().unwrap_or_default())
        .find(|own| own.contains(&format!("DW_AT_name\t(\"{name}\")")))
        .unwrap_or_else(|| panic!("no procedure {name} in:\n{info}"));
    let line = own.lines().find(|l| l.contains("DW_AT_type"))?;

    Some(line.split('"').nth(1).unwrap_or_default().to_string())
}

#[test]
fn procedures_name_their_result_types() {
    let tool = dwarfdump().expect("LLVM is needed: install it and point `LLVM_PREFIX` at it");

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-results-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("results.jai"),
            "prog",
            &["-backend", backend],
            None,
            true,
        );
        let file = debug_file(&exe);

        if let Err(text) = verify(&tool, &file) {
            panic!("llvm-dwarfdump --verify failed ({backend}):\n{text}");
        }

        let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &file);

        for (name, result) in [
            ("whole", Some("s64")),
            ("half", Some("float32")),
            ("corner", Some("Vec2")),
            ("nothing", None),
            // DWARF has one result: the first.
            ("pair", Some("u8")),
        ] {
            assert_eq!(
                result_of(&info, name).as_deref(),
                result,
                "{backend}: result of {name} in:\n{info}"
            );
        }
    }
}

#[test]
#[cfg(target_os = "linux")]
fn gdb_prints_what_a_procedure_returned() {
    need_tools(&["gdb"]);

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-finish-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("results.jai"),
            "prog",
            &["-backend", backend],
            None,
            false,
        );
        let mut gdb = toolchain::command("gdb");

        gdb.args(["-nx", "-batch", "-ex", "break whole", "-ex", "run"])
            .args(["-ex", "finish", "-ex", "ptype half", "-ex", "ptype nothing"])
            .arg(&exe);

        let out = test_support::process::output_within(&mut gdb, LLDB_LIMIT)
            .unwrap_or_else(|| panic!("gdb did not finish in {LLDB_LIMIT:?}"));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();

        for expected in [
            "Value returned is $1 = 5",
            "type = float32 (",
            "type = void (",
        ] {
            assert!(
                text.contains(expected),
                "{backend}: missing {expected:?} in:\n{text}"
            );
        }
    }
}

/// gdb passes a `float32` argument of a procedure that is not marked prototyped as a double, as C
/// does, and the called procedure reads garbage.
#[test]
#[cfg(target_os = "linux")]
fn gdb_calls_a_procedure_with_float_arguments() {
    need_tools(&["gdb"]);

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-call-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("results.jai"),
            "prog",
            &["-backend", backend],
            None,
            false,
        );
        let mut gdb = toolchain::command("gdb");

        gdb.args(["-nx", "-batch", "-ex", "break whole", "-ex", "run"])
            .args(["-ex", "print half(3)"])
            .arg(&exe);

        let out = test_support::process::output_within(&mut gdb, LLDB_LIMIT)
            .unwrap_or_else(|| panic!("gdb did not finish in {LLDB_LIMIT:?}"));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();

        assert!(text.contains("$1 = 1.5"), "{backend}:\n{text}");
    }
}
