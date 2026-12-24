//! Native backend acceptance: every corpus case with a runtime expectation
//! that passes under `jaic -interp` must also pass when built with a plain `jaic`
//! and executed as a native program.
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic_toolchain::quiet_crash;
use test_support::TempDir;
use test_support::jaic;
use test_support::repo::root as repo_root;

mod abi_layout;
#[path = "native/asm_bad_pointers.rs"]
mod asm_bad_pointers;
#[path = "native/c_abi.rs"]
mod c_abi;
// Linked against the NDK and run on a Linux x86-64 kernel.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "native/c_abi_android.rs"]
mod c_abi_android;
#[path = "native/c_abi_msvc.rs"]
mod c_abi_msvc;
#[path = "native/checks.rs"]
mod checks;
#[path = "native/constants.rs"]
mod constants;
// Unix shell stand-ins for the linker and the assembler.
#[cfg(unix)]
#[path = "native/direct_foreign_objects.rs"]
mod direct_foreign_objects;
#[path = "native/fibers_and_options.rs"]
mod fibers_and_options;
mod formatter_fixtures;
#[path = "native/formatter_headers.rs"]
mod formatter_headers;
#[path = "native/jaifmt_and_windows.rs"]
mod jaifmt_and_windows;
#[path = "native/llvm_intrinsics.rs"]
mod llvm_intrinsics;
#[path = "native/plugins_and_links.rs"]
mod plugins_and_links;
#[path = "native/sha_procedures.rs"]
mod sha_procedures;
// Windows' `long double` is a `double`: there is no x87 to compare with.
#[path = "native/inline_calls.rs"]
mod inline_calls;
#[cfg(all(target_arch = "x86_64", not(windows)))]
#[path = "native/soft_long_double.rs"]
mod soft_long_double;
#[path = "native/vector_ops.rs"]
mod vector_ops;
mod wasm_target;
#[path = "native/wide_scalars.rs"]
mod wide_scalars;
#[path = "native/x86_machine.rs"]
mod x86_machine;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

/// Whether Cranelift writes unoptimized builds on this host (LLVM writes arm64 Windows builds).
fn cranelift_builds_here() -> bool {
    !cfg!(all(windows, not(target_arch = "x86_64")))
}

/// The LLVM IR a build wrote to `path`, with the IR of the other codegen units appended. A build
/// with several units (`-codegen_units`) writes unit `n` to `x.n.ll` next to `x.ll`, so a
/// test that looks for a definition, or for the absence of one, reads all of them.
fn read_ir_parts(path: &Path) -> String {
    let mut text = std::fs::read_to_string(path).unwrap();
    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
    let extension = path.extension().unwrap().to_string_lossy().into_owned();

    for unit in 1.. {
        let part = path.with_file_name(format!("{stem}.{unit}.{extension}"));

        match std::fs::read_to_string(&part) {
            Ok(more) => text.push_str(&more),
            Err(_) => break,
        }
    }

    text
}

struct Case {
    id: String,
    source: PathBuf,
    exit_code: i32,
    stdout: String,
    /// The runtime error the program must stop with (any failing status, the message on
    /// stderr), instead of `exit_code`.
    error: Option<String>,
}

fn corpus_cases() -> Vec<Case> {
    let corpus = repo_root().join("tests/corpus");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(corpus.join("manifest.json")).unwrap()).unwrap();

    manifest["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| {
            let runtime = c.get("runtime")?;

            Some(Case {
                id: c["id"].as_str()?.to_string(),
                source: corpus.join(c["source"].as_str()?),
                exit_code: runtime["exit_code"].as_i64().unwrap_or(0) as i32,
                stdout: runtime["stdout"].as_str().unwrap_or("").to_string(),
                error: runtime["error"].as_str().map(str::to_string),
            })
        })
        .collect()
}

fn matches(case: &Case, output: &std::process::Output) -> bool {
    matches_printing(case, output, &case.stdout)
}

/// [`matches`], with `stdout` in place of the case's.
fn matches_printing(case: &Case, output: &std::process::Output, stdout: &str) -> bool {
    let status = match &case.error {
        Some(error) => {
            !output.status.success() && String::from_utf8_lossy(&output.stderr).contains(error)
        }
        None => output.status.code() == Some(case.exit_code),
    };
    status && String::from_utf8_lossy(&output.stdout) == stdout
}

/// The path of executable `name` in `dir` (`name.exe` on Windows, where `jaic` adds it).
fn exe_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// Build `source` natively into `dir` and run it.
fn build_and_run(source: &Path, dir: &Path, name: &str) -> Result<std::process::Output, String> {
    build_and_run_with(source, dir, name, &[])
}

/// Build `source` natively into `dir` with the extra `jaic` arguments `args`, and run it.
fn build_and_run_with(
    source: &Path,
    dir: &Path,
    name: &str,
    args: &[&str],
) -> Result<std::process::Output, String> {
    build_and_run_under(source, dir, name, args, None)
}

/// [`build_and_run_with`], the program run by `emulator` when this host cannot run it itself.
fn build_and_run_under(
    source: &Path,
    dir: &Path,
    name: &str,
    args: &[&str],
    emulator: Option<&str>,
) -> Result<std::process::Output, String> {
    let exe = exe_path(dir, name);
    let build = jaic!()
        .args(args)
        .arg(source)
        .arg("-exe")
        .arg(&exe)
        .current_dir(source.parent().unwrap())
        .output()
        .map_err(|e| e.to_string())?;

    if !build.status.success() {
        return Err(format!(
            "build failed: {}",
            String::from_utf8_lossy(&build.stderr)
        ));
    }

    let mut program = match emulator {
        Some(emulator) => {
            let mut command = Command::new(emulator);

            command.arg(&exe);
            command
        }
        None => Command::new(&exe),
    };

    quiet_crash::quiet(&mut program)
        .output()
        .map_err(|e| e.to_string())
}

#[test]
fn corpus_runs_natively_like_the_interpreter() {
    corpus_runs_natively_with("native-corpus", &["-backend", "llvm"]);
}

/// The Cranelift code generator (`crates/jaic-cranelift/src/lib.rs`) builds every corpus program
/// that LLVM does into one that behaves the same.
#[test]
fn corpus_runs_natively_with_cranelift() {
    corpus_runs_natively_with("native-corpus-cranelift", &["-backend", "cranelift"]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[test]
fn corpus_runs_natively_with_direct() {
    corpus_runs_natively_with("native-corpus-direct", &["-backend", "direct"]);
}

/// The same for x86-64 Android with our own code generator: linked statically against the NDK's
/// bionic, so the program runs on this Linux kernel without Android's dynamic linker. Needs the
/// Android NDK (`docs/targets/android.md`: `ANDROID_NDK_HOME`); without it every build fails
/// saying how to install it.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[ignore = "needs the Android NDK (docs/targets/android.md); run with --run-ignored all"]
fn corpus_runs_natively_for_android_with_direct() {
    corpus_runs_on_android_with_direct("x86_64-linux-android", None);
}

/// The same for arm64 Android, the programs run under `qemu-aarch64`.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[ignore = "needs the Android NDK (docs/targets/android.md) and qemu-aarch64; run with --run-ignored all"]
fn corpus_runs_natively_for_arm64_android_with_direct() {
    corpus_runs_on_android_with_direct("aarch64-linux-android", Some("qemu-aarch64"));
}

/// The corpus built by direct for the Android `triple` against static bionic. Its output is read
/// as logcat would show it (`c_abi_android::logged`).
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn corpus_runs_on_android_with_direct(triple: &str, emulator: Option<&str>) {
    let dir = TempDir::new("native-corpus-android-liblog");
    let liblog = c_abi_android::static_liblog(dir.path(), triple);

    corpus_runs_natively_under(
        &format!("native-corpus-direct-{triple}"),
        &[
            "-backend",
            "direct",
            "-target",
            triple,
            "-link_arg",
            "-static",
            "-link_arg",
            &liblog,
        ],
        emulator,
        |case| c_abi_android::logged(&case.stdout),
    );
}

/// Every corpus case the interpreter passes, built natively with `args` and run, passes too.
fn corpus_runs_natively_with(scratch: &str, args: &[&str]) {
    corpus_runs_natively_under(scratch, args, None, |case| case.stdout.clone());
}

/// [`corpus_runs_natively_with`], each program run by `emulator` when one is given and expected to
/// print `shown` of its case.
fn corpus_runs_natively_under(
    scratch: &str,
    args: &[&str],
    emulator: Option<&str>,
    shown: fn(&Case) -> String,
) {
    let dir = TempDir::new(scratch);
    let (mut checked, mut failures) = (0, Vec::new());

    for case in corpus_cases() {
        // Only cases the interpreter already passes are meaningful for the backend.
        let interp = jaic!()
            .arg("-interp")
            .arg(&case.source)
            .current_dir(case.source.parent().unwrap())
            .output()
            .unwrap();

        if !matches(&case, &interp) {
            continue;
        }

        checked += 1;

        match build_and_run_under(&case.source, &dir, &case.id, args, emulator) {
            Ok(native) if matches_printing(&case, &native, &shown(&case)) => {}
            Ok(native) => failures.push(format!(
                "{}: native exit {:?}, stdout {:?} (expected exit {}, stdout {:?})",
                case.id,
                native.status.code(),
                String::from_utf8_lossy(&native.stdout),
                case.exit_code,
                case.stdout
            )),
            Err(e) => failures.push(format!("{}: {e}", case.id)),
        }
    }

    assert!(checked > 0, "no corpus case passes under the interpreter");
    assert!(
        failures.is_empty(),
        "{} of {checked} cases differ natively:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn hello_world_builds_and_prints() {
    let dir = TempDir::new("native-hello");
    let source = dir.join("hello.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\nmain :: () { print(\"hello %!\\n\", 42); }\n",
    )
    .unwrap();
    let output = build_and_run(&source, &dir, "hello").unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "hello 42!\n");
    assert_eq!(output.status.code(), Some(0));
}

/// A baked global holding the address of a place inside a global is a `getelementptr` constant,
/// the form every object writer reads, not integer arithmetic on the address.
#[test]
fn interior_pointers_in_baked_globals_are_byte_offsets() {
    let dir = TempDir::new("native-interior-pointers");
    let source = repo_root().join("tests/compiler/regressions/no-reset-globals-baked.jai");
    let ir = dir.join("baked.ll");
    let build = jaic!()
        .args(["-backend", "llvm"])
        .arg(&source)
        .arg("-exe")
        .arg(exe_path(&dir, "baked"))
        .arg("-emit_ir")
        .arg(&ir)
        .current_dir(source.parent().unwrap())
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ir = read_ir_parts(&ir);

    assert!(ir.contains("getelementptr (i8, ptr @weights"), "{ir}");
    assert!(!ir.contains("(i64 ptrtoint (ptr @"), "{ir}");
}

/// The program's own unreferenced procedures are type-checked but not compiled in, nor what
/// only they (or an unreferenced global's initializer) call.
#[test]
fn unreferenced_code_is_not_compiled() {
    let dir = TempDir::new("native-unreferenced");
    let source = dir.join("unreferenced.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         unused_entry_qz :: () -> int { return only_from_unused_qz() + 1; }\n\
         only_from_unused_qz :: () -> int { return 41; }\n\
         unused_table_qz: [2] () -> int = .[only_from_unused_qz, unused_entry_qz];\n\
         used_helper_qz :: () -> int { return 7; }\n\
         main :: () { print(\"%\\n\", used_helper_qz()); }\n",
    )
    .unwrap();
    let ir = dir.join("unreferenced.ll");
    let exe = exe_path(&dir, "unreferenced");
    let build = jaic!()
        .args(["-backend", "llvm"])
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .arg("-emit_ir")
        .arg(&ir)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    // Every part, when `-codegen_units` divides the program: nothing unreferenced is compiled
    // into any of them.
    let ir = read_ir_parts(&ir);

    assert!(ir.contains("used_helper_qz"));
    assert!(
        !ir.contains("unused_entry_qz"),
        "an unreferenced procedure was compiled"
    );
    assert!(
        !ir.contains("only_from_unused_qz"),
        "a procedure only unreferenced code calls was compiled"
    );
    let run = Command::new(&exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "7\n");
}

/// A struct or union passed by value arrives as a pointer the callee copies from. The debug
/// A procedure that only does arithmetic, or calls only such procedures, pushes no stack trace node
/// even though it keeps its context in a slot; one that reads the context, asserts or calls through a
/// procedure value still does.
#[test]
fn quiet_procedures_push_no_stack_trace_node() {
    let dir = TempDir::new("native-quiet-procedures");
    let source = dir.join("quiet.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         leaf_qz :: (a: int, b: int) -> int { return a - b; }\n\
         chain_qz :: (a: int) -> int { return leaf_qz(a, 1) + leaf_qz(a, 2); }\n\
         reads_qz :: () -> bool { return context.stack_trace != null; }\n\
         through_qz :: (f: (int, int) -> int) -> int { return f(3, 4); }\n\
         rec_qz :: (n: int) -> int { if n < 2 return n; return rec_qz(n - 1) + rec_qz(n - 2); }\n\
         ping_qz :: (n: int) -> int { if n == 0 return 0; return pong_qz(n - 1) + 1; }\n\
         pong_qz :: (n: int) -> int { if n == 0 return 0; return ping_qz(n - 1) + 1; }\n\
         main :: () { print(\"% % % % %\\n\", chain_qz(5), reads_qz(), through_qz(leaf_qz), rec_qz(10), ping_qz(7)); }\n",
    )
    .unwrap();
    let ir = dir.join("quiet.ll");
    let exe = exe_path(&dir, "quiet");
    let build = jaic!()
        .args(["-backend", "llvm"])
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .arg("-emit_ir")
        .arg(&ir)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ir = read_ir_parts(&ir);
    let pushes_node = |name: &str| {
        ir.split("\ndefine ")
            .skip(1)
            .find(|f| {
                f.lines()
                    .next()
                    .is_some_and(|l| l.contains(&format!("@{name}.")))
            })
            .unwrap_or_else(|| panic!("{name} is compiled"))
            // The body ends at its closing brace: what follows is the rest of the module, or
            // the header of the next part when the procedure is the last one in its part.
            .split("\n}\n")
            .next()
            .unwrap()
            .contains("@trace_info.")
    };

    assert!(!pushes_node("leaf_qz"));
    assert!(!pushes_node("chain_qz"));
    assert!(!pushes_node("rec_qz"), "a procedure that only calls itself");
    assert!(!pushes_node("ping_qz") && !pushes_node("pong_qz"));
    assert!(pushes_node("reads_qz"));
    assert!(pushes_node("through_qz"));
    let run = Command::new(&exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "7 true -1 55 7\n");
}

/// A procedure that returns early without calling anything pushes its stack trace node only on the
/// paths that go on: what the callees see (names, call lines, depth; after a branch, in a loop,
/// through recursion) is what it was when every procedure pushed on entry.
#[test]
fn stack_trace_node_is_pushed_before_the_first_use() {
    let dir = TempDir::new("native-late-trace-push");
    let source = dir.join("late.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         trace :: () {\n\
             node := context.stack_trace;\n\
             while node { print(\"%:%/% \", node.info.name, node.line_number, node.call_depth); node = node.next; }\n\
             print(\"\\n\");\n\
         }\n\
         early :: (n: int) {\n\
             if n == 0 return;\n\
             if n == 1 {\n\
                 trace();\n\
                 return;\n\
             }\n\
             early(n - 1);\n\
         }\n\
         looped :: (n: int) {\n\
             if n < 0 return;\n\
             for 0..n {\n\
                 trace();\n\
             }\n\
         }\n\
         branchy :: (n: int) {\n\
             total := 0;\n\
             if n > 5 {\n\
                 total = n * 2;\n\
             } else {\n\
                 trace();\n\
             }\n\
             if total > 0 trace();\n\
         }\n\
         main :: () {\n\
             early(0);\n\
             early(3);\n\
             looped(-1);\n\
             looped(1);\n\
             branchy(2);\n\
             branchy(9);\n\
         }\n",
    )
    .unwrap();
    let output = build_and_run(&source, &dir, "late").unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "trace:4/5 early:10/4 early:13/3 early:13/2 main:32/1 \n\
         trace:4/3 looped:18/2 main:34/1 \n\
         trace:4/3 looped:18/2 main:34/1 \n\
         trace:4/3 branchy:26/2 main:35/1 \n\
         trace:4/3 branchy:28/2 main:36/1 \n"
    );
}

/// info's prologue spill of parameters must store only scalars: storing that pointer into the
/// parameter's slot wrote 8 bytes into a smaller slot, which corrupted neighbouring locals
/// (crashes at -O0 on Linux) and tripped the sanitizers' bounds checks.
#[test]
fn small_aggregate_parameters_are_not_spilled_as_pointers() {
    let dir = TempDir::new("native-small-aggregate-params");
    let source = dir.join("small.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         Tiny :: struct { a: u8; b: u8; }\n\
         Word :: union { bits: u32; real: float32; }\n\
         sum_small_qz :: (t: Tiny, w: Word, n: s64) -> s64 { return t.a + t.b + w.bits + n; }\n\
         main :: () { print(\"%\\n\", sum_small_qz(.{ 1, 2 }, .{ bits = 1000 }, 4)); }\n",
    )
    .unwrap();
    let ir = dir.join("small.ll");
    let exe = exe_path(&dir, "small");
    let build = jaic!()
        .args(["-backend", "llvm"])
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .arg("-emit_ir")
        .arg(&ir)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ir = read_ir_parts(&ir);
    let body = ir
        .split("\ndefine ")
        .skip(1)
        .find(|f| {
            f.lines()
                .next()
                .is_some_and(|l| l.contains("@sum_small_qz"))
        })
        .expect("sum_small_qz is compiled");
    let prologue = body.split("\nb0:").next().unwrap();
    let mut sizes = jaic::fxhash::HashMap::default();

    for line in prologue.lines() {
        if let Some((slot, rest)) = line.trim().split_once(" = alloca [")
            && let Some((bytes, _)) = rest.split_once(" x i8]")
        {
            sizes.insert(slot.to_string(), bytes.parse::<u64>().unwrap());
        }
    }

    for line in prologue.lines() {
        let line = line.trim();

        if let Some(rest) = line.strip_prefix("store ptr ")
            && let Some((_, slot)) = rest.split_once(", ptr ")
        {
            let slot = slot.split(',').next().unwrap();

            assert!(
                sizes.get(slot).is_some_and(|&n| n >= 8),
                "a pointer is stored into the {:?}-byte slot {slot}: {line}\n{prologue}",
                sizes.get(slot)
            );
        }
    }

    let run = Command::new(&exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "1007\n");
}

/// Compiler and C ABI regressions whose bugs showed only in compiled code.
#[test]
fn compiler_and_abi_regressions_run_natively() {
    regressions_run_natively_with("native-stdlib-tests", &["-backend", "llvm"]);
}

/// The same with the Cranelift code generator (`crates/jaic-cranelift/src/lib.rs`).
#[test]
fn compiler_and_abi_regressions_run_natively_with_cranelift() {
    regressions_run_natively_with("native-stdlib-tests-cranelift", &["-backend", "cranelift"]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[test]
fn compiler_and_abi_regressions_run_natively_with_direct() {
    regressions_run_natively_with("native-stdlib-tests-direct", &["-backend", "direct"]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[test]
fn examples_run_the_same_with_direct() {
    examples_run_the_same_with("direct");
}

/// Every program of `examples/` that prints the same each run behaves the same built with
/// Cranelift as with LLVM.
#[test]
fn examples_run_the_same_with_cranelift() {
    examples_run_the_same_with("cranelift");
}

/// Build and run the deterministic programs of `examples/` with LLVM and with `backend`, and
/// compare their exit codes and output.
fn examples_run_the_same_with(backend: &str) {
    let dir = TempDir::new(&format!("native-examples-{backend}"));
    let mut failures = Vec::new();

    for example in [
        "arrays-and-strings",
        "basics",
        "compile-time-record",
        "files",
        "machine",
        "memory",
        "metaprogramming",
        "polymorphism",
        "raymarch",
        "runtime-safety",
        "sum",
        "type-variants",
        "using-records",
    ] {
        let source = repo_root().join("examples").join(example).join("main.jai");
        let run = |backend: &str| {
            let name = format!("{example}-{backend}");

            build_and_run_with(&source, &dir, &name, &["-backend", backend])
                .map(|out| (out.status.code(), out.stdout))
        };
        let (llvm, other) = (run("llvm"), run(backend));

        if llvm != other {
            failures.push(format!("{example}: llvm {llvm:?}\n{backend} {other:?}"));
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Build and run each compiler and C ABI regression with the extra `jaic` arguments `args`.
fn regressions_run_natively_with(scratch: &str, args: &[&str]) {
    let dir = TempDir::new(scratch);

    for name in [
        "struct-literal-overrides-default-string",
        "array-literal-view-lifetime",
        "over-aligned-allocation",
        "proc-sentinel-constant",
        "add-context-constant",
        "posix-stat-and-mutex",
        "no-reset-globals-baked",
        "intrinsic-byte-lookup",
        "poly-inference-forms",
        "run-result-frozen-values",
        "hash-table-remove-while-iterating",
        "signed-bit-pattern-constants",
        "named-decimal-constants",
        "for-iterator-value-semantics",
        "case-constant-forms",
        "ifx-target-type",
        "using-local-members",
        "struct-body-own-member-default",
        "loop-forms",
        "if-case-forms",
        "procedure-forms",
        "struct-and-using-forms",
        "string-and-array-forms",
        "hash-table-operations",
        "context-forms",
        "type-and-constant-forms",
        "operator-literal-operands",
        "operator-literal-overloads",
        "ifx-untyped-then-arm",
        "ifx-overflowing-constant",
        "xx-binary-operand",
        "poly-procedure-type-alias",
        "bake-arguments-type-variables",
        "for-range-mixed-integer-types",
        "compound-assignment-lists",
        "bare-poly-struct-parameters",
        "multiple-assignment-targets",
        "operator-procedure-of-call",
        "placeholder-struct-members",
        "global-procedure-variable",
        "insert-load-in-body",
        "anonymous-aggregate-statement",
        "bake-arguments-context",
        "run-result-untyped-integer",
        "many-results",
        "compound-assignment",
    ] {
        // This tests the POSIX process sentinel ABI; Windows has its own SDK regressions.
        if cfg!(windows) && name == "proc-sentinel-constant" {
            continue;
        }

        let source = repo_root().join(match name {
            "proc-sentinel-constant" => {
                "stdlib/Compiler/tests/proc-sentinel-constant.jai".to_string()
            }
            "posix-stat-and-mutex" => "stdlib/POSIX/tests/stat-and-mutex.jai".to_string(),
            _ => format!("tests/compiler/regressions/{name}.jai"),
        });
        let output = build_and_run_with(&source, &dir, name, args).unwrap();

        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "ok\n",
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// File reads preserve piped standard input and EOF; the fixture owns
/// line splitting because File exports no `read_stdin_line` helper.
#[test]
fn stdin_lines_are_read_natively() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = TempDir::new("native-stdin-lines");
    let source = repo_root().join("tests/compiler/native/stdin-lines/main.jai");
    let exe = exe_path(&dir, "stdin-lines");
    let build = jaic!()
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .current_dir(source.parent().unwrap())
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut child = Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();

    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"one\r\n\ntwo words\nlast")
        .unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "[one][][two words][last]\n"
    );
}

/// The instruction tests (expectations recorded on x86 hardware, or hand-computed for AVX-512)
/// in compiled code, whose instructions run as written. A test whose instructions this processor
/// lacks is computed instead, and says so.
#[test]
fn asm_instructions_run_natively() {
    // Another processor cannot hold these blocks; it computes them for x86-64 instead.
    if !cfg!(target_arch = "x86_64") {
        for name in ASM_TESTS {
            assert_runs_interpreted_for_x64(name);
        }

        return;
    }

    let (here, lacking): (Vec<&str>, Vec<&str>) = ASM_TESTS
        .into_iter()
        .partition(|name| processor_has_the_instructions_of(name));

    asm_instructions_run_natively_with("native-asm-tests", &[], &here);

    for name in lacking {
        eprintln!("{name}: this processor lacks its instructions, so it was not run natively");
        assert_runs_interpreted_for_x64(name);
    }
}

/// Whether this processor has what `name` of `ASM_TESTS` needs beyond AVX2, FMA, AES and
/// PCLMULQDQ, which every x86-64 machine the tests run on has.
fn processor_has_the_instructions_of(name: &str) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        let avx512 = || {
            std::arch::is_x86_feature_detected!("avx512f")
                && std::arch::is_x86_feature_detected!("avx512bw")
                && std::arch::is_x86_feature_detected!("avx512dq")
                && std::arch::is_x86_feature_detected!("avx512vl")
                && std::arch::is_x86_feature_detected!("avx512cd")
                && std::arch::is_x86_feature_detected!("avx512vpopcntdq")
        };

        match name {
            "asm-avx512-masks" => avx512(),
            "asm-f16c-sha-gfni" => {
                avx512()
                    && std::arch::is_x86_feature_detected!("f16c")
                    && std::arch::is_x86_feature_detected!("gfni")
                    && std::arch::is_x86_feature_detected!("sha")
            }
            _ => true,
        }
    }

    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = name;
        false
    }
}

/// `rbx` survives a block with `cpuid`, on the LLVM and the direct backend. Only x86-64 has the
/// register and the instruction.
#[cfg(target_arch = "x86_64")]
#[test]
fn asm_cpuid_keeps_rbx() {
    let name = "asm-rbx-survives";

    asm_instructions_run_natively_with("native-asm-rbx", &[], &[name]);
    asm_instructions_run_natively_with("direct-asm-rbx", &["-backend", "direct"], &[name]);
}

/// Values live around a block that takes registers of each class are unchanged, those C keeps
/// across a call included, with the optimized LLVM build and the direct backend, which has no
/// optimized one. Each host runs the blocks of its own CPU.
#[test]
fn asm_keeps_the_values_around_a_block() {
    let name = "asm-live-values";

    asm_instructions_run_natively_with("native-asm-live", &["-o"], &[name]);
    asm_instructions_run_natively_with("direct-asm-live", &["-backend", "direct"], &[name]);
}

/// The `#asm` instruction tests, in `tests/compiler/regressions`; the last two are string compares.
const ASM_TESTS: [&str; 8] = [
    "asm-aggregate-operands",
    "asm-reciprocal-estimates",
    "asm-scalar-extended",
    "asm-simd-extended",
    "asm-avx512-masks",
    "asm-f16c-sha-gfni",
    "asm-string-compare",
    "asm-string-compare-operands",
];

/// `#asm ARM64` on every host: compile time computes each instruction.
#[test]
fn asm_arm64_runs_at_compile_time() {
    let source = repo_root().join("tests/compiler/regressions/asm-arm64.jai");
    let output = jaic!()
        .args(["-check", "-os", "linux", "-cpu", "arm64"])
        .arg(&source)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The same program built for arm64 and run under `qemu-aarch64`: LLVM, and direct placing the
/// words itself.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn asm_arm64_runs_under_emulation() {
    let dir = TempDir::new("native-asm-arm64");

    for (name, program, args) in [
        ("default", "asm-arm64", &[][..]),
        ("optimized", "asm-arm64", &["-o"][..]),
        ("direct", "asm-arm64", &["-backend", "direct"][..]),
        ("live-optimized", "asm-live-values", &["-o"][..]),
        (
            "live-direct",
            "asm-live-values",
            &["-backend", "direct"][..],
        ),
    ] {
        let source = repo_root().join(format!("tests/compiler/regressions/{program}.jai"));
        let exe = dir.join(name);
        let build = jaic!()
            .args(args)
            .args(["-target", "aarch64-linux-gnu", "-exe"])
            .arg(&exe)
            .arg(&source)
            .current_dir(dir.path())
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new("qemu-aarch64")
            .args(["-L", "/usr/aarch64-linux-gnu"])
            .arg(&exe)
            .output()
            .expect(
                "arm64 runs need qemu-aarch64 and the arm64 C library \
                 (Debian: `apt install qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`)",
            );

        assert_eq!(String::from_utf8_lossy(&run.stdout), "ok\n", "{name}");
    }
}

/// The SHA extension instructions run as instructions with each backend where the processor has
/// them (x86-64 with SHA-NI, as GitHub's runners do). Elsewhere the program says why it did not
/// run them, and so does the test.
#[test]
fn asm_sha_instructions_run_where_the_processor_has_them() {
    let dir = TempDir::new("native-asm-sha");
    let source = repo_root().join("tests/compiler/regressions/asm-sha-hardware.jai");

    for (name, args) in [
        ("llvm", &[][..]),
        ("cranelift", &["-backend", "cranelift"][..]),
        ("direct", &["-backend", "direct"][..]),
    ] {
        let output = build_and_run_with(&source, &dir, name, args).unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);

        assert!(
            stdout == "ok\n" || stdout.starts_with("skip: "),
            "{name}: {stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );

        if stdout != "ok\n" {
            eprintln!("{name}: SHA instructions not run: {}", stdout.trim_end());
        }
    }
}

/// Build and run the `#asm` instruction tests `names` with the extra `jaic` arguments `args`.
fn asm_instructions_run_natively_with(scratch: &str, args: &[&str], names: &[&str]) {
    let dir = TempDir::new(scratch);

    for &name in names {
        let source = repo_root().join(format!("tests/compiler/regressions/{name}.jai"));
        let output = build_and_run_with(&source, &dir, name, args).unwrap();

        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "ok\n",
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// The SSE4.2 string compares give the same results when interpreted, whatever the host.
#[test]
fn asm_string_compares_run_interpreted() {
    for name in ["asm-string-compare", "asm-string-compare-operands"] {
        assert_runs_interpreted_for_x64(name);
    }
}

/// Run the `#asm` test `name` interpreted, as a program for x86-64, on any host.
fn assert_runs_interpreted_for_x64(name: &str) {
    let source = repo_root().join(format!("tests/compiler/regressions/{name}.jai"));
    let output = jaic!()
        .args(["-interp", "-cpu", "x64"])
        .arg(&source)
        // The program computes every part rather than asking the host what it has.
        .args(["--", "emulated"])
        .output()
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ok\n",
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Workspaces a `#run` creates without adding any source have nothing to compile: `jaic`
/// used to link each one as an executable without `main` and fail.
#[test]
fn empty_workspaces_write_no_output() {
    let dir = TempDir::new("native-empty-workspaces");
    let source = repo_root().join("tests/compiler/regressions/compiler-workspace-ids.jai");
    let output = build_and_run(&source, &dir, "workspace-ids").unwrap();

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let source = repo_root().join("tests/compiler/semantics/workspace-identity.jai");
    let output = build_and_run(&source, &dir, "workspace-identity").unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
    let interpreted = jaic!().arg("-interp").arg(source).output().unwrap();

    assert!(
        interpreted.status.success(),
        "{}",
        String::from_utf8_lossy(&interpreted.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout), "ok\n");
}

/// Compiled code maintains `context.stack_trace` (`jaic::stack_trace::instrument`): call lines, depth,
/// a trace through an inline procedure, and the trace an assertion prints.
#[test]
fn stack_traces() {
    let dir = TempDir::new("native-stack-trace");
    let ok = repo_root().join("tests/compiler/regressions/stack-trace-line-through-inline.jai");
    let output = build_and_run(&ok, &dir, "through-inline").unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
    let source = dir.join("trace.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         depth :: () -> int { n := 0; node := context.stack_trace; while node { n += 1; node = node.next; } return n; }\n\
         inner :: () -> int { return depth(); }\n\
         main :: () {\n\
             print(\"% %\\n\", depth(), inner());\n\
             assert(false, \"boom\");\n\
         }\n",
    )
    .unwrap();
    let output = build_and_run(&source, &dir, "trace").unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "2 3\n");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        stderr.contains("assertion failed: boom\nstack trace:\n")
            && stderr.contains("    main at "),
        "{stderr}"
    );
    assert!(
        stderr.contains("trace.jai:6\n") && !stderr.contains("assert_helper"),
        "{stderr}"
    );
    // The runtime reports the caller location; absolute-versus-relative
    // presentation is not a compatibility contract.
    assert!(
        stderr.lines().next().unwrap().contains("trace.jai:6:")
            && stderr
                .lines()
                .any(|line| line.contains("main at ") && line.ends_with("trace.jai:6")),
        "{stderr}"
    );
    assert!(!output.status.success());
}

/// `-backend cranelift` says which code generator wrote the program, and a build that needs
/// what Cranelift does not compile is written by LLVM instead, with the reason on the same line.
#[test]
fn cranelift_names_itself_and_hands_llvm_what_it_cannot_build() {
    let dir = TempDir::new("native-cranelift-fallback");
    let hello = dir.join("hello.jai");

    std::fs::write(
        &hello,
        "#import \"Basic\";\nmain :: () { print(\"ok\\n\"); }\n",
    )
    .unwrap();
    // Cranelift has none of these blocks' instructions; each CPU has its own.
    let asm = repo_root().join(if cfg!(target_arch = "x86_64") {
        "tests/compiler/regressions/asm-string-compare.jai"
    } else {
        "tests/compiler/regressions/asm-arm64.jai"
    });

    // Cranelift builds for Linux, macOS and x64 Windows; LLVM writes arm64 Windows builds.
    let unoptimized = if cfg!(all(windows, not(target_arch = "x86_64"))) {
        "llvm"
    } else {
        "cranelift"
    };

    for (source, args, backend) in [
        (&hello, &[][..], unoptimized),
        (&hello, &["-o"][..], "llvm"),
        (&asm, &[][..], "llvm"),
    ] {
        let exe = exe_path(&dir, "program");
        let output = jaic!()
            .env("JAIC_PROGRESS", "plain")
            .args(["-backend", "cranelift"])
            .args(args)
            .arg(source)
            .arg("-exe")
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{args:?} {source:?}: {stderr}");
        let line = test_support::status::backend(&stderr)
            .unwrap_or_else(|| panic!("no backend on the codegen row: {stderr}"));
        let text = line.as_str();

        assert!(
            text.starts_with(&format!("{backend} ")),
            "{args:?} {source:?}: {line}"
        );

        if backend == "llvm" {
            assert!(
                text.contains(" (fallback: Cranelift does not support "),
                "{line}"
            );
        }

        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "ok\n",
            "{args:?} {source:?}"
        );
    }
}

/// `-verbose` prints the tool lines whatever the progress mode, so a pipe or a log sees them;
/// without it nothing is printed there.
#[test]
fn verbose_tool_lines_do_not_depend_on_progress() {
    let dir = TempDir::new("native-verbose-pipe");
    let hello = dir.join("hello.jai");

    std::fs::write(
        &hello,
        "#import \"Basic\";\nmain :: () { print(\"ok\\n\"); }\n",
    )
    .unwrap();

    for (args, shown) in [(&["-verbose"][..], true), (&[][..], false)] {
        let output = test_support::jaic!()
            .env("JAIC_PROGRESS", "off")
            .args(args)
            .arg(&hello)
            .arg("-exe")
            .arg(exe_path(&dir, "program"))
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{args:?}: {stderr}");
        assert_eq!(
            stderr
                .lines()
                .any(|l| l.trim_start().starts_with("backend ")),
            shown,
            "{args:?}: {stderr}"
        );
    }
}

/// `JACKET_TEST_BACKEND` names the code generator of unoptimized builds
/// (`-unoptimized_backend`): a build that asks for optimization stays with LLVM, and a test that
/// names its own `-backend` builds with that one.
#[test]
fn the_harness_backend_yields_to_the_tests_own() {
    if !cranelift_builds_here() {
        return;
    }

    let dir = TempDir::new("native-harness-backend");
    let hello = dir.join("hello.jai");

    std::fs::write(
        &hello,
        "#import \"Basic\";\nmain :: () { print(\"ok\\n\"); }\n",
    )
    .unwrap();

    // (harness backend, the test's flags, the backend that writes the build)
    for (harness, args, backend) in [
        // Unoptimized: the harness's, where jaic alone would choose Cranelift.
        ("llvm", &[][..], "llvm"),
        // Optimized: LLVM, whatever the harness names.
        ("cranelift", &["-o"][..], "llvm"),
        // The test's own `-backend` wins.
        ("llvm", &["-backend", "cranelift"][..], "cranelift"),
    ] {
        let output = test_support::command::jaic_unflagged(JAIC)
            .args(test_support::command::harness_flags(
                None,
                Some(harness.as_ref()),
            ))
            .env("JAIC_PROGRESS", "plain")
            .args(args)
            .arg(&hello)
            .arg("-exe")
            .arg(exe_path(&dir, "program"))
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{args:?}: {stderr}");
        let line = test_support::status::backend(&stderr)
            .unwrap_or_else(|| panic!("{args:?}: no backend: {stderr}"));

        assert!(
            line.starts_with(&format!("{backend} ")) && !line.contains("fallback"),
            "{args:?}: {line}"
        );
    }
}

/// Without `-backend`, unoptimized builds use Cranelift and optimized builds LLVM, and the
/// backend shows on the `codegen` row.
#[test]
fn unoptimized_builds_default_to_cranelift() {
    // Windows builds are LLVM's, so there is no default to show; the fallback test covers its line.
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-default-backend");
    let hello = dir.join("hello.jai");

    std::fs::write(
        &hello,
        "#import \"Basic\";\nmain :: () { print(\"ok\\n\"); }\n",
    )
    .unwrap();

    for (args, backend) in [
        (&["-verbose"][..], Some("cranelift")),
        (&["-o"][..], Some("llvm")),
        (&[][..], Some("cranelift")),
    ] {
        let exe = exe_path(&dir, "program");
        let output = test_support::command::jaic_unflagged(JAIC)
            .env("JAIC_PROGRESS", "plain")
            .args(args)
            .arg(&hello)
            .arg("-exe")
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{args:?}: {stderr}");
        let line = test_support::status::backend(&stderr);

        match backend {
            Some(backend) => {
                let line = line.unwrap_or_else(|| panic!("{args:?}: no backend: {stderr}"));

                assert!(
                    line.starts_with(&format!("{backend} ")) && !line.contains("fallback"),
                    "{args:?}: {line}"
                );
            }
            None => assert!(line.is_none(), "{args:?}: {stderr}"),
        }

        let run = Command::new(&exe).output().unwrap();

        assert_eq!(String::from_utf8_lossy(&run.stdout), "ok\n", "{args:?}");
    }
}
