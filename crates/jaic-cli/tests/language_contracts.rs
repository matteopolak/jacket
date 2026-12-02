//! The public-language contract programs in `tests/compiler/language`, one row of its
//! `manifest.json` each. `mode` is `interp` (run with `-interp`, compare stdout), `check`
//! (`-check` passes), `check_error` (`-check` fails with `expected_stderr_contains`) or `native`
//! (built and run, compare stdout). `flags` are extra jaic flags; `modules/` is an import folder
//! for every row.
use std::process::Command;

use test_support::TempDir;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

#[test]
fn language_contract_programs() {
    let root = test_support::repo::path("tests/compiler/language");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let dir = TempDir::new("language-contracts");
    let mut failures = Vec::new();

    for case in manifest.as_array().unwrap() {
        let text = |key: &str| case[key].as_str().unwrap_or_default();
        let name = text("name");
        let source = root.join(text("main"));
        let flags: Vec<&str> = case["flags"]
            .as_array()
            .map(|flags| flags.iter().filter_map(|flag| flag.as_str()).collect())
            .unwrap_or_default();
        let executable = dir.join(name);
        let mut command = Command::new(JAIC);

        command
            .arg(&source)
            .arg("-import_dir")
            .arg(root.join("modules"))
            .args(&flags)
            .current_dir(source.parent().unwrap());

        match text("mode") {
            "interp" => command.args(["-interp", "-no_workspace_output"]),
            "check" | "check_error" => command.arg("-check"),
            "native" => command.arg("-exe").arg(&executable),
            other => panic!("{name}: unknown mode `{other}`"),
        };

        let output = command.output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let passed = match text("mode") {
            "check_error" => {
                !output.status.success() && stderr.contains(text("expected_stderr_contains"))
            }
            "check" => output.status.success(),
            "interp" => output.status.success() && stdout == text("expected_stdout"),
            _ => {
                output.status.success() && {
                    let run = Command::new(&executable).output().unwrap();

                    run.status.success()
                        && String::from_utf8_lossy(&run.stdout) == text("expected_stdout")
                }
            }
        };

        if !passed {
            failures.push(format!(
                "{name} ({}): exit {:?}\n{stdout}{stderr}",
                text("covers"),
                output.status.code()
            ));
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
