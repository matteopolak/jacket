//! Each variable is declared in its own file, which for a macro's local is not the procedure's.
use super::*;

/// The file of the `DW_AT_decl_file` of the variable `name`, as `llvm-dwarfdump` spells it.
fn file_of(info: &str, name: &str) -> String {
    let entry = info
        .split("DW_TAG_")
        .find(|entry| entry.contains(&format!("DW_AT_name\t(\"{name}\")")))
        .unwrap_or_else(|| panic!("no variable {name} in:\n{info}"));
    let line = entry
        .lines()
        .find(|l| l.contains("DW_AT_decl_file"))
        .unwrap_or_else(|| panic!("{name} has no file:\n{entry}"));

    line.split('"').nth(1).unwrap_or_default().to_string()
}

#[test]
fn a_variable_of_another_files_macro_is_declared_in_that_file() {
    let tool = dwarfdump().expect("LLVM is needed: install it and point `LLVM_PREFIX` at it");

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-files-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("decl_file.jai"),
            "prog",
            &["-backend", backend],
            None,
            true,
        );
        let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &debug_file(&exe));

        for (name, file) in [
            ("own", "decl_file.jai"),
            ("from_macro", "decl_file_macro.jai"),
        ] {
            let found = file_of(&info, name);

            assert!(found.ends_with(file), "{backend}: {name} is in {found}");
        }
    }
}
