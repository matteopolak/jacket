//! `unportable_asm`: an `#asm` block that a build for one of the project's CPUs cannot hold.
use std::{path::Path, process::Command};

use test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    std::fs::write(root.join(path), text).unwrap();
}

/// What `jailint -A all -W unportable_asm` prints for `source` in a project with `settings`.
fn lint(name: &str, settings: &str, source: &str) -> String {
    let root = TempDir::new(name);

    write(&root, "jacket.toml", settings);
    write(&root, "a.jai", source);
    let stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
        .current_dir(&*root)
        .env("JAIC_STDLIB", stdlib)
        .args([
            "--color",
            "never",
            "-A",
            "all",
            "-W",
            "unportable_asm",
            "a.jai",
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    // 1 where the machine's own compile cannot build the block either.
    assert!(matches!(output.status.code(), Some(0 | 1)), "{stderr}");
    String::from_utf8(output.stdout).unwrap()
}

fn findings(out: &str) -> usize {
    out.matches("warning[unportable_asm]").count()
}

const X86: &str = "f :: () { n: s64; #asm { mov n, 1; } }\nmain :: () { f(); }\n";

#[test]
fn an_unguarded_block_is_reported_for_the_cpu_it_cannot_build_for() {
    let out = lint("asm-x86", "", X86);

    assert_eq!(findings(&out), 1, "{out}");
    assert!(
        out.contains("this x86-64 `#asm` block does not build for arm64"),
        "{out}"
    );
    assert!(out.contains("#if CPU == .X64"), "{out}");
}

#[test]
fn an_arm64_block_is_reported_for_x64() {
    let out = lint(
        "asm-arm",
        "",
        "f :: () { n: s64; #asm ARM64 { mov.x n, 1; } }\nmain :: () { f(); }\n",
    );

    assert_eq!(findings(&out), 1, "{out}");
    assert!(
        out.contains("this arm64 `#asm` block does not build for x64"),
        "{out}"
    );
}

#[test]
fn guarded_blocks_and_blocks_only_compile_time_runs_are_quiet() {
    let out = lint(
        "asm-quiet",
        "",
        "f :: () { n: s64; #if CPU == .X64 { #asm { mov n, 1; } } }\n\
         g :: () -> s64 { n: s64; #asm { mov n, 1; } return n; }\n\
         N :: #run g();\n\
         main :: () { f(); x := N; }\n",
    );

    assert_eq!(findings(&out), 0, "{out}");
}

#[test]
fn a_procedure_nothing_calls_is_checked() {
    let out = lint(
        "asm-uncalled",
        "",
        "f :: () { n: s64; #asm { mov n, 1; } }\nmain :: () {}\n",
    );

    assert_eq!(findings(&out), 1, "{out}");
}

#[test]
fn the_stated_cpus_decide() {
    let only_x64 = "[lint.portability]\ncpus = [\"x64\"]\n";

    assert_eq!(findings(&lint("asm-only-x64", only_x64, X86)), 0);

    let limited = "[lint.portability.platforms]\n\"a.jai\" = [\"x64\"]\n";

    assert_eq!(findings(&lint("asm-limited", limited, X86)), 0);

    let comment = format!("// jailint: platforms(x64)\n{X86}");

    assert_eq!(findings(&lint("asm-comment", "", &comment)), 0);

    // A test that says which CPU it runs on is built for no other.
    let header = format!("// test: only(.X64, reason = \"it is about x86\")\n{X86}");

    assert_eq!(findings(&lint("asm-test-header", "", &header)), 0);
}

#[test]
fn a_comment_allows_a_block() {
    let out = lint(
        "asm-allow",
        "",
        "f :: () {\n    n: s64;\n    // jailint: allow(unportable_asm)\n    #asm { mov n, 1; }\n}\nmain :: () { f(); }\n",
    );

    assert_eq!(findings(&out), 0, "{out}");
}
