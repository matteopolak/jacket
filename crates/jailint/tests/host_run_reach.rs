//! A procedure only `#run,host` reaches is compile-time code in a cross build too, where the
//! run is compiled for this machine by another compiler than the one being linted.
use std::process::Command;

use test_support::TempDir;

const PROGRAM: &str = r#"#import "Basic";

only_compile_time :: () -> [] string {
    labels := NewArray(2, string);
    for *label: labels label.* = tprint("first-%", it_index);
    return labels;
}

also_run_time :: () -> [] string {
    labels := NewArray(2, string);
    for *label: labels label.* = tprint("second-%", it_index);
    return labels;
}

HOST :: #run,host only_compile_time();
BOTH :: #run,host also_run_time();

main :: () {
    kept := also_run_time();
    print("% % %\n", HOST, BOTH, kept);
}
"#;

#[test]
fn a_cross_build_knows_what_only_host_runs_reach() {
    let root = TempDir::new("host-run-reach");
    let other = if cfg!(target_os = "macos") {
        "linux"
    } else {
        "macos"
    };

    std::fs::write(
        root.join("jacket.toml"),
        "[lint.rules]\ntemp_storage_escape = \"warn\"\n",
    )
    .unwrap();
    std::fs::write(root.join("a.jai"), PROGRAM).unwrap();

    for target in [&[][..], &["-os", other, "-A", "platform_leak"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
            .current_dir(&root)
            .args(["--color", "never"])
            .args(target)
            .arg("a.jai")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        assert_eq!(
            text.matches("warning[temp_storage_escape]").count(),
            1,
            "{target:?}\n{text}"
        );
        assert!(text.contains("second-%"), "{target:?}\n{text}");
    }
}

/// The host compiler loads its own copy of each file; it is not one the rules can judge.
#[test]
fn a_suppression_in_a_cross_build_with_a_host_run_is_used() {
    let root = TempDir::new("host-run-suppression");
    let other = if cfg!(target_os = "macos") {
        "linux"
    } else {
        "macos"
    };
    let program = "same :: (a: float, b: float) -> bool {\n    // jailint: allow(float_equality): the test's own\n    return a == b;\n}\n\nONE :: #run,host 1;\n\nmain :: () {\n    same(ONE, 2);\n}\n";

    std::fs::write(
        root.join("jacket.toml"),
        "[lint.rules]\nfloat_equality = \"warn\"\n",
    )
    .unwrap();
    std::fs::write(root.join("a.jai"), program).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
        .current_dir(&root)
        .args([
            "--color",
            "never",
            "-D",
            "warnings",
            "-os",
            other,
            "-A",
            "platform_leak",
            "a.jai",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
