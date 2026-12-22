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
