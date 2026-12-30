//! Public AST/printer roundtrips through real source-built tools.
use std::{path::PathBuf, process::Command};

use test_support::process::success_with_stdout as success;
use test_support::{TempDir, toolchain};

const CASES: &[(&str, &str)] = &[
    ("../stdlib/Compiler/tests/code-copy-syntax.jai", "ok\n"),
    (
        "../stdlib/Compiler/tests/using-records-preserve-filters.jai",
        "ok\n",
    ),
    (
        "fixtures/code-roundtrip/using-parameter-roundtrip.jai",
        "using parameters ok\n",
    ),
    (
        "fixtures/code-roundtrip/named-while-roundtrip.jai",
        "named while roundtrip ok\n",
    ),
    (
        "fixtures/code-roundtrip/named-literal-target-roundtrip.jai",
        "named literal targets ok\n",
    ),
    ("fixtures/code-roundtrip/code-record-defaults.jai", ""),
    ("fixtures/code-roundtrip/inherited-record-defaults.jai", ""),
    (
        "fixtures/code-roundtrip/compiler-derived-record-defaults.jai",
        "",
    ),
    (
        "fixtures/code-roundtrip/late-import-conditional-procedure.jai",
        "",
    ),
    (
        "fixtures/code-roundtrip/postfix-cast-roundtrip.jai",
        "postfix casts ok\n",
    ),
    (
        "fixtures/code-roundtrip/edited-nodes-roundtrip.jai",
        "edited nodes ok\n",
    ),
    ("compiler/regressions/checked-operand-types.jai", ""),
    (
        "fixtures/code-roundtrip/aligned-struct-roundtrip.jai",
        "aligned structs ok\n",
    ),
    (
        "fixtures/code-roundtrip/printed-source.jai",
        "printed source ok\n",
    ),
    (
        "fixtures/code-roundtrip/location-directives-after-effects.jai",
        "location directives ok\n",
    ),
    (
        "fixtures/code-roundtrip/constant-procedure-roundtrip.jai",
        "constant procedure roundtrip ok\n",
    ),
];

fn source(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests")
        .join(path)
}

#[test]
fn filtered_parameters_and_caller_visible_while_roundtrip_in_the_interpreter() {
    for &(path, expected) in CASES {
        success(
            test_support::jaic!()
                .arg(source(path))
                .arg("-interp")
                .output()
                .unwrap(),
            expected,
        );
    }
}

#[test]
fn unsupported_edits_are_rejected() {
    for (path, message) in [
        (
            "fixtures/code-roundtrip/code-record-reset-tag.jai",
            "cannot serialize an uninitialized syntax node",
        ),
        (
            "fixtures/code-roundtrip/changed-kind-rejected.jai",
            "cannot serialize a node whose kind was changed without rebuilding its record",
        ),
        (
            "fixtures/code-roundtrip/assignment-value-rejected.jai",
            "an assignment cannot be used as an expression",
        ),
    ] {
        let output = test_support::jaic!()
            .arg(source(path))
            .arg("-check")
            .output()
            .unwrap();

        assert!(!output.status.success(), "{path}");
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(stderr.contains(message), "{path}: {stderr}");
    }
}

#[cfg(feature = "llvm")]
#[test]
fn graph_roundtrips_execute_native_at_o0_and_o2() {
    let dir = TempDir::new("code-roundtrips");

    for (i, &(path, expected)) in CASES.iter().enumerate() {
        for opt in ["-O0", "-O2"] {
            let executable = dir.join(format!("case-{i}{opt}"));

            success(
                test_support::jaic!()
                    .arg(source(path))
                    .args([opt, "-exe"])
                    .arg(&executable)
                    .output()
                    .unwrap(),
                "",
            );
            success(Command::new(executable).output().unwrap(), expected);
        }
    }
}

#[cfg(feature = "llvm")]
#[test]
fn edited_parameter_filters_and_named_literal_targets_execute_as_real_wasi_commands() {
    if !toolchain::require_all(&["node"]) {
        return;
    }

    let dir = TempDir::new("code-roundtrip-wasi");

    for (i, (path, expected)) in [CASES[1], CASES[3], CASES[4], CASES[5], CASES[6], CASES[9]]
        .into_iter()
        .enumerate()
    {
        let module = dir.join(format!("syntax-{i}.wasm"));

        success(
            test_support::jaic!()
                .arg(source(path))
                .args(["-os", "wasm", "-exe"])
                .arg(&module)
                .output()
                .unwrap(),
            "",
        );
        let runner = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/browser/run_foundations_wasm.ts");

        success(
            toolchain::command("node")
                .arg(runner)
                .arg(module)
                .output()
                .unwrap(),
            expected,
        );
    }
}
