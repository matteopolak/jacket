//! `export_unit` writes the same records under every `JAIC_*_SCRAMBLE` seed
//! (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//! The records name things symbolically, so the order types, procedures and symbols were
//! numbered in cannot show in them.
use std::path::PathBuf;

use test_support::determinism::assert_stable;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn records(unit: &str) -> String {
    let entry = root()
        .join("tests/fixtures/unit-cache")
        .join(unit)
        .join("module.jai");
    let output = assert_stable(
        &PathBuf::from(env!("CARGO_BIN_EXE_jaic")),
        &entry,
        &["-dev_unit_records"],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_small_unit_exports_the_same_records_under_every_seed() {
    let text = records("small");

    for expected in [
        "name: \"LIMIT\"",
        "name: \"Point\"",
        "name: \"twice\"",
        "name: \"add\"",
        "Failed(",
        "Template(",
        "nested_types",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }

    assert!(!text.contains("TypeId"), "{text}");
}

#[test]
fn a_constant_holding_pointers_is_written_as_what_they_point_at() {
    let text = records("pointers");

    // The strings of the array, not the compiler's numbering of the globals that hold them.
    for expected in ["Pointers(", "String(", "NAMES"] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }

    assert!(!text.contains("GlobalId"), "{text}");
}

#[test]
fn a_program_compiles_the_same_with_a_unit_read_from_the_store() {
    let dir = std::env::temp_dir().join(format!("jaic-unit-store-{}", std::process::id()));
    let store = dir.join("store");
    let program = dir.join("main.jai");
    let jaic = || test_support::jaic!();

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &program,
        "#import \"Bit_Operations\";\n\nmain :: () {\n    x: u32 = 6;\n    y := popcount(x);\n}\n",
    )
    .unwrap();

    let written = jaic()
        .args(["-dev_unit_records", "-dev_unit_store"])
        .arg(&store)
        .arg(root().join("stdlib/Bit_Operations/module.jai"))
        .output()
        .unwrap();

    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert!(store.join("Bit_Operations__module.jai.unit").is_file());

    let plain = jaic().arg("-check").arg(&program).output().unwrap();
    let stored = jaic()
        .args(["-check", "-dev_unit_store"])
        .arg(&store)
        .arg(&program)
        .output()
        .unwrap();

    assert!(
        plain.status.success(),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert_eq!(plain.status.code(), stored.status.code());
    assert_eq!(plain.stdout, stored.stdout);
    assert_eq!(plain.stderr, stored.stderr);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn runtime_support_is_written_with_the_parameters_it_is_loaded_with() {
    let entry = root().join("stdlib/Runtime_Support/module.jai");
    let output = assert_stable(
        &PathBuf::from(env!("CARGO_BIN_EXE_jaic")),
        &entry,
        &["-dev_unit_records"],
    );
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    for param in [
        "DEFINE_SYSTEM_ENTRY_POINT",
        "DEFINE_INITIALIZATION",
        "ENABLE_BACKTRACE_ON_CRASH",
    ] {
        assert!(text.contains(param), "{param}\n{text}");
    }
}

#[test]
fn a_nested_type_that_points_at_itself_is_written_once() {
    let text = records("nested_cycle");

    let nested = text.split("nested_types").nth(1).expect("nested types");

    assert_eq!(
        nested.matches("\"Inner\",\n            ],").count(),
        1,
        "{text}"
    );
}

#[test]
fn every_unit_a_program_loads_can_be_read_from_the_store() {
    let dir = std::env::temp_dir().join(format!("jaic-unit-loaded-{}", std::process::id()));
    let store = dir.join("store");
    let jaic = || test_support::jaic!();
    let good = dir.join("good.jai");
    let bad = dir.join("bad.jai");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &good,
        "#import \"Basic\";\n\nmain :: () {\n    print(\"%\\n\", 3);\n}\n",
    )
    .unwrap();
    std::fs::write(
        &bad,
        "#import \"Basic\";\n\nmain :: () {\n    x: s64 = \"text\";\n    print(\"%\\n\", y);\n}\n",
    )
    .unwrap();

    let written = jaic()
        .args(["-check", "-dev_unit_store_loaded", "-dev_unit_store"])
        .arg(&store)
        .arg(&good)
        .output()
        .unwrap();

    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    // The units the program needs are there, `Basic` and `Runtime_Support` among them.
    let names: Vec<String> = std::fs::read_dir(&store)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();

    assert!(names.iter().any(|n| n.starts_with("Basic__")), "{names:?}");
    assert!(
        names.iter().any(|n| n.starts_with("Runtime_Support__")),
        "{names:?}"
    );

    for program in [&good, &bad] {
        let plain = jaic().arg("-check").arg(program).output().unwrap();
        let stored = jaic()
            .args(["-check", "-dev_unit_store"])
            .arg(&store)
            .arg(program)
            .output()
            .unwrap();

        assert_eq!(plain.status.code(), stored.status.code());
        assert_eq!(plain.stdout, stored.stdout);
        assert_eq!(
            String::from_utf8_lossy(&plain.stderr),
            String::from_utf8_lossy(&stored.stderr)
        );
    }

    std::fs::remove_dir_all(&dir).ok();
}

/// A struct of a stored unit is read and laid out when something names it, not when the unit is
/// declared, as one compiled from source is: a program that names none of `Basic`'s structs lays
/// out no more from the store than from source.
#[test]
fn a_stored_units_structs_are_laid_out_only_when_named() {
    let dir = std::env::temp_dir().join(format!("jaic-unit-structs-{}", std::process::id()));
    let store = dir.join("store");
    let program = dir.join("program.jai");
    let jaic = || test_support::jaic!();
    let layouts = |args: &[&std::ffi::OsStr]| -> u64 {
        let out = jaic()
            .args(["-check", "-timings_raw", "-threads", "1"])
            .args(args)
            .arg(&program)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();

        assert!(out.status.success(), "{stderr}");
        stderr
            .lines()
            .find_map(|l| l.strip_prefix("jaic-stat: struct-layouts "))
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or_else(|| panic!("no struct-layouts line in {stderr}"))
    };

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &program,
        "#import \"Basic\";\nmain :: () { print(\"hi\\n\"); }\n",
    )
    .unwrap();
    let written = jaic()
        .args(["-check", "-dev_unit_store_loaded", "-dev_unit_store"])
        .arg(&store)
        .arg(&program)
        .output()
        .unwrap();

    assert!(written.status.success());
    let from_source = layouts(&[]);
    let from_store = layouts(&["-dev_unit_store".as_ref(), store.as_os_str()]);

    println!("struct layouts: {from_source} from source, {from_store} from the store");
    assert!(
        from_store <= from_source,
        "{from_store} layouts from the store, {from_source} from source"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_pointer_to_a_polymorphic_struct_of_another_unit_is_recorded_by_name() {
    let fixture = root().join("tests/fixtures/unit-cache/poly-struct");
    let output = test_support::jaic!()
        .args(["-dev_unit_records", "-import_dir"])
        .arg(&fixture)
        .arg(fixture.join("Holds_Box/module.jai"))
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("PolyStruct"));
}
