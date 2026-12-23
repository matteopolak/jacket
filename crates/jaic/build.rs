//! Writes the table of the libraries jacket builds (`tools/bindings/recipes/*.toml`), which the message for a
//! library that is missing for a target reads: module name, the systems its recipe builds for, and whether it is a
//! library of the system, which has no C code to compile.
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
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
        // The keys of the top level, which end at the first table.
        let top = text.lines().take_while(|line| !line.starts_with('['));
        let mut module = None;
        let mut systems = String::from("[\"macos\", \"linux\", \"windows\"]");

        for line in top {
            match line.split_once(" = ") {
                Some(("module", value)) => module = Some(value.to_owned()),
                Some(("systems", value)) => value.clone_into(&mut systems),
                _ => {}
            }
        }

        let module = module.unwrap_or_else(|| panic!("{}: no `module`", path.display()));
        let of_system = text.lines().any(|line| line.starts_with("system-library"));

        writeln!(table, "    ({module}, &{systems}, {of_system}),").expect("writing to a string");
    }

    table.push_str("]\n");

    // Cargo's own variable, which only a build script reads.
    #[allow(clippy::disallowed_methods)]
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));

    std::fs::write(out.join("recipes.rs"), table).expect("writable OUT_DIR");
}
