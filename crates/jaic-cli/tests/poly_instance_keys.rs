//! Ours: a polymorphic procedure instantiated with a baked array or view constant is named, and
//! keyed, by what the constant holds: never by the number of the global its data went into, which
//! a build that takes kept bodies from `-cache` hands out in another order than the build that
//! kept them.

/// The functions the executable `exe` defines, sorted by name; `None` on Windows, where the
/// `.pdb` names a function by its source name and the executable keeps no linker symbol names,
/// which carry the instance keys these tests read.
fn defined(exe: &std::path::Path) -> Option<Vec<String>> {
    if cfg!(windows) {
        test_support::toolchain::skip(
            "a Windows executable keeps source names, not the linker symbols that hold instance keys",
        );

        return None;
    }

    let mut names: Vec<String> = test_support::toolchain::function_symbols(exe)
        .into_iter()
        .map(|name| {
            // Mach-O puts an underscore before every C symbol.
            name.strip_prefix('_')
                .filter(|_| cfg!(target_vendor = "apple"))
                .map_or(name.clone(), str::to_string)
        })
        .collect();

    names.sort();
    Some(names)
}

/// Builds `source` into `dir/name` with `-cache cache`, and returns the functions it defines.
fn build(source: &std::path::Path, dir: &test_support::TempDir, name: &str) -> Option<Vec<String>> {
    let exe = dir
        .path()
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let out = test_support::jaic!()
        .args(["-quiet", "-cache"])
        .arg(dir.path().join("cache"))
        .arg("-exe")
        .arg(&exe)
        .arg(source)
        .current_dir(source.parent().unwrap())
        .output()
        .expect("jaic runs");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    defined(&exe)
}

/// `fwd :: ($names: ..string)` bakes its arguments into a constant view: the warm build names
/// its instances as the cold one did.
#[test]
fn a_warm_build_names_baked_view_instances_as_the_cold_build() {
    let source = test_support::repo::path("tests/compiler/regressions/poly-inference-forms.jai");
    let dir = test_support::TempDir::new("poly-instance-keys-cache");
    let (Some(cold), Some(warm)) = (build(&source, &dir, "cold"), build(&source, &dir, "warm"))
    else {
        return;
    };

    assert!(cold.iter().any(|name| name.starts_with("fwd#")), "{cold:?}");
    assert_eq!(cold, warm);
}

/// Two baked lists of as many strings of one length, but different strings, are two instances
/// with two names: the key follows the view to its strings, not only to its descriptor.
#[test]
fn baked_lists_of_different_strings_are_named_apart() {
    let dir = test_support::TempDir::new("poly-instance-keys-apart");
    let source = dir.write(
        "lists.jai",
        "#import \"Basic\";\n\
         first :: ($names: ..string) -> string { return names[0]; }\n\
         main :: () { print(\"% %\\n\", first(\"ab\", \"cd\"), first(\"xy\", \"zw\")); }\n",
    );
    let Some(names) = build(&source, &dir, "lists") else {
        return;
    };
    let instances: Vec<&String> = names.iter().filter(|n| n.starts_with("first#")).collect();

    assert_eq!(instances.len(), 2, "{names:?}");
    assert_ne!(
        instances[0].split('.').next(),
        instances[1].split('.').next(),
        "{instances:?}"
    );
}
