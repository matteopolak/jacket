//! Writes the table of the libraries jacket builds (`tools/bindings/recipes/*.toml`), which the message for a
//! library that is missing for a target reads: module name, the systems its recipe builds for, and whether it is a
//! library of the system, which has no C code to compile.

// Cargo's variables for a build script are not the user's settings `jacket_config::env` declares.
#![allow(clippy::disallowed_methods)]

use std::fmt::Write as _;
use std::path::PathBuf;

/// `cfg(asan)` for a build under `AddressSanitizer`, which the code that reuses stacks has to tell
/// (`cfg(sanitize)` itself takes a nightly toolchain).
fn sanitizer_cfg() {
    println!("cargo::rustc-check-cfg=cfg(asan)");

    if std::env::var_os("CARGO_CFG_SANITIZE")
        .is_some_and(|list| list.to_string_lossy().split(',').any(|s| s == "address"))
    {
        println!("cargo::rustc-cfg=asan");
    }
}

fn main() {
    sanitizer_cfg();

    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/bindings/recipes");

    println!("cargo::rerun-if-changed={}", folder.display());

    let mut paths: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
        .map(|entry| entry.expect("a readable folder").path())
        .filter(|path| path.extension().is_some_and(|e| e == "toml"))
        .collect();

    paths.sort();

    let mut table = String::from("&[\n");

    for path in paths {
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let recipe: toml::Table =
            toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let module = recipe
            .get("module")
            .and_then(toml::Value::as_str)
            .unwrap_or_else(|| panic!("{}: no `module`", path.display()));
        // A recipe that names no system builds for the three desktops.
        let systems: Vec<&str> = match recipe.get("systems") {
            None => vec!["macos", "linux", "windows"],
            Some(systems) => systems
                .as_array()
                .and_then(|array| array.iter().map(toml::Value::as_str).collect())
                .unwrap_or_else(|| panic!("{}: `systems` is not a list of names", path.display())),
        };
        let of_system = names_system_library(&recipe);

        writeln!(table, "    ({module:?}, &{systems:?}, {of_system}),")
            .expect("writing to a string");
    }

    table.push_str("]\n");

    // Cargo's own variable, which only a build script reads.
    #[allow(clippy::disallowed_methods)]
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));

    std::fs::write(out.join("recipes.rs"), table).expect("writable OUT_DIR");
}

/// Whether any table of `recipe` has a `system-library`: it is then a library of the system.
fn names_system_library(recipe: &toml::Table) -> bool {
    recipe.contains_key("system-library")
        || recipe
            .values()
            .filter_map(toml::Value::as_table)
            .any(names_system_library)
}
