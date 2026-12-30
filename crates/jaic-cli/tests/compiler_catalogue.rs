//! Diagnostics for public compiler capabilities this compiler does not provide.
use std::path::PathBuf;

use test_support::TempDir;

#[test]
fn quoted_insert_executes_its_local_assertions_and_rejects_local_duplicates() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/semantics/insert-same-scope-declarations.jai"))
        .arg("-interp")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/semantics/insert-same-scope-duplicate-rejected.jai"))
        .arg("-check")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("`first` is already declared in this scope")
    );
}

#[test]
fn custom_iteration_remove_and_operator_values_preserve_semantics() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    for name in ["custom-for-array-remove", "operator-name-values"] {
        let output = test_support::jaic!()
            .env("JAIC_STDLIB", root.join("stdlib"))
            .arg(root.join(format!("tests/compiler/semantics/{name}.jai")))
            .arg("-interp")
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{name}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/semantics/custom-for-range-remove-rejected.jai"))
        .arg("-check")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("remove needs a for loop over an array, not a range of numbers")
    );
}

#[test]
fn an_operator_declared_beside_its_type_works_behind_a_qualified_namespace() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = TempDir::new("operator-namespace-visibility");
    let source = dir.join("main.jai");

    std::fs::write(
        &source,
        "Probe :: #import \"Operator_Probe\"; main :: () { value: Probe.Scalar; result := -value; }\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(source)
        .arg("-check")
        .arg("-I")
        .arg(root.join("tests/compiler/semantics/modules"))
        .output()
        .unwrap();
    // Not in scope through `Probe`, but declared beside the operand's type, so it is found.
    let error = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{error}");
}

#[test]
fn called_library_body_interception_and_filters_complete_successfully() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    for path in [
        "tests/fixtures/profiler-context/profiler-stdlib-bodies.jai",
        "tests/compiler/semantics/interception-canonical-bodies.jai",
    ] {
        let output = test_support::jaic!()
            .env("JAIC_STDLIB", root.join("stdlib"))
            .arg(root.join(path))
            .arg("-check")
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{path}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn decimal_required_precision_rejects_implicit_narrowing() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    for name in [
        "decimal-implicit-narrowing-rejected",
        "code-roundtrip-narrowing-rejected",
    ] {
        let output = test_support::jaic!()
            .env("JAIC_STDLIB", root.join("stdlib"))
            .arg(root.join(format!("tests/compiler/semantics/{name}.jai")))
            .arg("-check")
            .output()
            .unwrap();

        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("requires float64 precision"));
    }
}

#[test]
fn source_reconstruction_executes_original_semantics_and_retains_rejections() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    for name in [
        "statements",
        "control",
        "types",
        "attributes",
        "imports",
        "literals",
        "assembly",
        "aliases",
        "enum-members",
        "array-flags",
        "directives",
        "module-map",
    ] {
        let output = test_support::jaic!()
            .env("JAIC_STDLIB", root.join("stdlib"))
            .arg(root.join(format!(
                "tests/compiler/semantics/code-roundtrip-{name}.jai"
            )))
            .arg("-interp")
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{name}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/semantics/code-modify-control.jai"))
        .arg("-check")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn retained_member_and_real_library_bodies_are_modifiable() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    for path in [
        "tests/compiler/semantics/code-modify-body-flags.jai",
        "tests/compiler/semantics/code-modify-members.jai",
        "tests/compiler/semantics/code-modify-from-nodes.jai",
        "tests/compiler/metaprograms/profiler-member-modify.jai",
        "tests/compiler/metaprograms/profiler-stdlib-modify.jai",
        "tests/compiler/metaprograms/profiler-array-local-modify.jai",
        "tests/compiler/metaprograms/profiler-enum-modify.jai",
        "tests/compiler/metaprograms/profiler-index-modify.jai",
        "tests/compiler/metaprograms/profiler-declared-type-modify.jai",
        "tests/compiler/metaprograms/modify-plain-directives.jai",
    ] {
        let output = test_support::jaic!()
            .env("JAIC_STDLIB", root.join("stdlib"))
            .arg(root.join(path))
            .arg("-check")
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{path}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn unavailable_debugger_is_a_required_diagnostic() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/semantics/compiler-debugger-unavailable.jai"))
        .arg("-check")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("developer_debug requires compiler debugger support")
    );
}

#[test]
fn baking_context_arguments_into_a_struct_is_rejected() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/semantics/context-bake-struct-rejected.jai"))
        .arg("-check")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("context arguments can only be baked into a procedure")
    );
}

/// What one catalogue program must do.
enum Expect {
    /// Exit with this status and print exactly this.
    Run(i32, &'static str),
    /// Fail to compile with a diagnostic containing this.
    Reject(&'static str),
}

/// Programs under `tests/compiler`, each run from its own folder: metaprograms that check the
/// messages they intercept, language rules, and rejections with the diagnostic they must give.
#[test]
fn catalogue_programs_run_or_reject_as_recorded() {
    use Expect::{Reject, Run};

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cases: &[(&str, &[&str], Expect)] = &[
        (
            "rejections/assert-after-compile-time-malloc.jai",
            &[],
            Reject("#assert failed: the program's own assert"),
        ),
        (
            "rejections/codex-get-pointer.jai",
            &[],
            Reject("no overload of `get` matches"),
        ),
        (
            "rejections/codex-put-aggregate.jai",
            &[],
            Reject("no overload of `put` matches"),
        ),
        (
            "rejections/generator-default-query-private.jai",
            &[],
            Reject("unknown identifier `gm_template_default_type`"),
        ),
        (
            "rejections/context-parameter-duplicates.jai",
            &["-import_dir", "../metaprograms"],
            Reject("member `original_context_value` is declared more than once"),
        ),
        ("metaprograms/binary-result-type.jai", &[], Run(0, "")),
        (
            "metaprograms/binary-result-type-static-if.jai",
            &[],
            Run(0, ""),
        ),
        (
            "metaprograms/binary-result-type-procedure-cast.jai",
            &[],
            Run(0, ""),
        ),
        ("metaprograms/constant-array-address.jai", &[], Run(0, "")),
        ("metaprograms/context-import-late.jai", &[], Run(0, "ok\n")),
        (
            "metaprograms/exists-added-on-import.jai",
            &[],
            Run(0, "ok\n"),
        ),
        (
            "metaprograms/poly-struct-added-late.jai",
            &[],
            Run(0, "ok\n"),
        ),
        (
            "metaprograms/top-level-directives-wait.jai",
            &[],
            Run(0, "late run\nok\n"),
        ),
        (
            "metaprograms/exists-decided-before-all-we-can.jai",
            &[],
            Run(0, "ok\n"),
        ),
        (
            "metaprograms/file-message-defines-placeholder.jai",
            &[],
            Run(0, "file message\nrun\nok\n"),
        ),
        ("metaprograms/intercept-left-early.jai", &[], Run(0, "ok\n")),
        ("metaprograms/context-module-alias.jai", &[], Run(0, "ok\n")),
        (
            "metaprograms/empty-generated-field.jai",
            &[],
            Reject("expected expression, found `:`"),
        ),
        ("metaprograms/code-node-compat-names.jai", &[], Run(0, "")),
        ("metaprograms/elsewhere-header-flags.jai", &[], Run(0, "")),
        (
            "metaprograms/generic-caller-location-export.jai",
            &[],
            Run(0, ""),
        ),
        ("metaprograms/late-source-driver.jai", &[], Run(0, "ok\n")),
        (
            "metaprograms/lint-relative-include.jai",
            &["-import_dir", "relative-include-modules"],
            Run(0, ""),
        ),
        (
            "metaprograms/procedure-edit-driver.jai",
            &[],
            Run(0, "ok\n"),
        ),
        (
            "metaprograms/profiler-interpreted-modules.jai",
            &[],
            Run(0, "ok\nok\n"),
        ),
        (
            "metaprograms/protobuf-format-field.jai",
            &[],
            Run(0, "ok\n"),
        ),
        (
            "metaprograms/protobuf-identifier-classification.jai",
            &[],
            Run(
                0,
                "underscore alpha=false alnum=true; letter alpha=true alnum=true; digit \
                 alpha=false alnum=true\n",
            ),
        ),
        (
            "semantics/debug-private-state-facade.jai",
            &[],
            Run(0, "ok\n"),
        ),
        (
            "semantics/default-type-image.jai",
            &[],
            Run(0, "void\n{void, 0}\n"),
        ),
        ("semantics/forward-enum-dependencies.jai", &[], Run(5, "")),
        ("semantics/foreign-data-reexport/main.jai", &[], Run(0, "")),
        (
            "semantics/operator-symbol-filters/operator-prefixed-filter.jai",
            &[],
            Reject("unknown identifier `operator-`"),
        ),
        (
            "semantics/operator-symbol-filters/symbol-filter.jai",
            &[],
            Run(0, ""),
        ),
        (
            "semantics/operator-symbol-filters/symbol-s128.jai",
            &[],
            Run(0, ""),
        ),
        (
            "semantics/typed-struct-arguments/compiler-extension-named-pattern.jai",
            &[],
            Run(0, ""),
        ),
        (
            "semantics/typed-struct-arguments/negative-family.jai",
            &[],
            Reject("Other(s64, 20) is not an instance of this struct"),
        ),
        (
            "semantics/typed-struct-arguments/negative-fixed-value.jai",
            &[],
            Reject("does not match parameter type `*Parcel(s64, 21)`"),
        ),
        (
            "semantics/typed-struct-arguments/negative-payload.jai",
            &[],
            Reject("argument of type `u64` does not match parameter type `s64`"),
        ),
        (
            "semantics/typed-struct-arguments/public.jai",
            &[],
            Run(0, ""),
        ),
        (
            "semantics/typed-struct-arguments/typed-capacity.jai",
            &[],
            Run(0, ""),
        ),
        (
            "runtime-reducers/toml-nonheap/numeric-distinct-negative.jai",
            &[],
            Reject("argument of type `Distinct_Number` does not match parameter type `float64`"),
        ),
        (
            "runtime-reducers/toml-nonheap/numeric-variants.jai",
            &[],
            Run(0, "base numeric formatting ok\n"),
        ),
        (
            "runtime-reducers/toml-nonheap/tagged-choice-types.jai",
            &[],
            Run(0, ""),
        ),
        (
            "runtime-reducers/toml-nonheap/union-format.jai",
            &[],
            Run(
                0,
                "count short: {COUNT, 37}\ntext short: {TEXT, chosen}\ncount long: {COUNT, \
                 37}\ntext long: {TEXT, chosen}\n",
            ),
        ),
        (
            "runtime-reducers/toml-nonheap/union-metadata.jai",
            &[],
            Run(0, "union metadata/layout ok\n"),
        ),
        (
            "regressions/negative/array-add-short-literal.jai",
            &[],
            Reject("not enough values in this struct literal (no value for member `weight`)"),
        ),
        (
            "regressions/negative/bare-enum-member-of-another-enum.jai",
            &[],
            Reject("`FAST` is a member of enum `Mode`"),
        ),
        (
            "regressions/negative/bare-enum-member-of-an-unused-enum.jai",
            &[],
            Reject("`FAST` is a member of enum `Mode`"),
        ),
    ];
    let mut failures = Vec::new();

    for (path, flags, expect) in cases {
        let path = root.join("tests/compiler").join(path);
        let mode = match expect {
            Run(..) => "-interp",
            Reject(_) => "-check",
        };
        let output = test_support::jaic!()
            .env("JAIC_STDLIB", root.join("stdlib"))
            .current_dir(path.parent().unwrap())
            .arg(path.file_name().unwrap())
            .arg(mode)
            .args(*flags)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let passed = match expect {
            Run(code, expected) => output.status.code() == Some(*code) && stdout == *expected,
            Reject(diagnostic) => !output.status.success() && stderr.contains(diagnostic),
        };

        if !passed {
            failures.push(format!(
                "{}: status {:?}\nstdout: {stdout}\nstderr: {stderr}",
                path.display(),
                output.status
            ));
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Declarations inside a static `#if` keep their place in the source: the second of two identical
/// overloads is reported, and the first is the note, whether or not the first sits in the `#if`.
#[test]
fn static_if_declarations_keep_source_order() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = test_support::jaic!()
        .env("JAIC_STDLIB", root.join("stdlib"))
        .arg(root.join("tests/compiler/regressions/negative/static-if-declaration-order.jai"))
        .arg("-check")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{stderr}");

    let error = stderr
        .lines()
        .find(|l| l.contains("proc-two-procedures-name"))
        .unwrap_or_else(|| panic!("{stderr}"));
    let note = stderr
        .lines()
        .find(|l| l.contains("the first declaration"))
        .unwrap_or_else(|| panic!("{stderr}"));

    assert!(error.contains("order.jai:7:1"), "{stderr}");
    assert!(note.contains("order.jai:4:5"), "{stderr}");
}
