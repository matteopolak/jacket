//! Compile-time code in a cross build costs the same for every instance of a module: the work
//! the host twin does for one `#run` does not grow with how many files the program has loaded.
use std::{fs, path::Path};

/// A target other than the machine running the test, so `#run,host` uses the host twin.
fn foreign_os() -> &'static str {
    ["linux", "macos", "windows"]
        .into_iter()
        .find(|os| *os != std::env::consts::OS)
        .unwrap()
}

/// The `jaic-stat` lines `-check` printed for a program with `copies` instances of a generated
/// module, each running compile-time code.
fn stats(dir: &Path, copies: usize) -> String {
    fs::create_dir_all(dir).unwrap();
    let mut text = String::new();

    for i in 0..copies {
        text += &format!(
            "G{i} :: #import \"Extensions/Protobuf/Schema\"(TEXT = \"syntax=\\\"proto3\\\"; message M{i} {{ int32 a=1; }}\");\n"
        );
    }

    // The twin is made for the first `#run,host`.
    text += "HOST :: #run,host 1;\nmain :: () {}\n";
    let main = dir.join(format!("main_{copies}.jai"));

    fs::write(&main, text).unwrap();
    let output = test_support::jaic!()
        .arg(&main)
        .args([
            "-check",
            "-no_dce",
            "-timings_raw",
            "-no_color",
            "-os",
            foreign_os(),
        ])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    stderr.into_owned()
}

/// The value of the `jaic-stat: <name>` line in `stderr`.
fn stat(stderr: &str, name: &str) -> u64 {
    stderr
        .lines()
        .find_map(|line| line.strip_prefix(&format!("jaic-stat: {name} ")))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or_else(|| panic!("no `jaic-stat: {name}` line in {stderr}"))
}

#[test]
fn a_cross_build_makes_one_host_twin() {
    let dir = std::env::temp_dir().join(format!("cross-run-twins-{}", std::process::id()));
    let twins = stat(&stats(&dir, 4), "host-twins-built");

    fs::remove_dir_all(&dir).ok();
    assert_eq!(twins, 1, "{twins} host twins for one program");
}

#[test]
fn each_instance_of_a_generated_module_costs_the_same_in_a_cross_build() {
    let dir = std::env::temp_dir().join(format!("cross-run-scaling-{}", std::process::id()));

    // From two on: the first instance also pays for what the instances share.
    let [two, four, eight] = [2, 4, 8].map(|copies| stats(&dir, copies));

    for name in ["file-path-copies", "pending-expansions"] {
        let [two, four, eight] = [&two, &four, &eight].map(|text| stat(text, name));
        // Per instance, the second step must not cost more than a little over the first.
        let (first, second) = ((four - two) / 2, (eight - four) / 4);

        assert!(
            second <= first + first / 4 + 8,
            "{name}: {two}, {four}, {eight} for 2, 4 and 8 instances"
        );
    }

    fs::remove_dir_all(&dir).ok();
}
