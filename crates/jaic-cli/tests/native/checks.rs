//! Runtime checks in native builds.
use std::process::Command;

use jaic_toolchain::quiet_crash;
use test_support::TempDir;

use super::{build_and_run_with, exe_path, jaic, repo_root};

/// Arithmetic overflow checks in a native build: `Build_Options.arithmetic_overflow_check` on a
/// workspace that writes an executable, and `#no_aoc` switching them off again.
#[test]
fn arithmetic_overflow_checks() {
    arithmetic_overflow_checks_with(&[]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[test]
fn arithmetic_overflow_checks_with_direct() {
    arithmetic_overflow_checks_with(&["-backend", "direct"]);
}

/// [`arithmetic_overflow_checks`] with the extra `jaic` arguments `args`.
fn arithmetic_overflow_checks_with(args: &[&str]) {
    let dir = TempDir::new(&format!("native-overflow{}", args.join("")));
    // (name, mode, body of main, run succeeds, stdout, text stderr must contain)
    let cases: [(&str, &str, &str, bool, &str, &str); 9] = [
        (
            "off",
            "OFF",
            "x: u8 = 250; y: u8 = 10; print(\"%\\n\", x + y);",
            true,
            "4\n",
            "",
        ),
        (
            "nonfatal",
            "NONFATAL",
            "x: u8 = 250; y: u8 = 10; print(\"%\\n\", x + y);",
            true,
            "4\n",
            "arithmetic overflow computing 250 + 10 as u8",
        ),
        (
            "fatal-add",
            "FATAL",
            "x: u8 = 250; y: u8 = 10; print(\"%\\n\", x + y);",
            false,
            "",
            "arithmetic overflow computing 250 + 10 as u8",
        ),
        (
            "fatal-sub",
            "FATAL",
            "x: s64 = -0x7fff_ffff_ffff_ffff; y: s64 = 5; print(\"%\\n\", x - y);",
            false,
            "",
            "as s64",
        ),
        (
            "fatal-mul",
            "FATAL",
            "x: u32 = 70000; print(\"%\\n\", x * x);",
            false,
            "",
            "70000 * 70000 as u32",
        ),
        (
            "fatal-u64-high-bit",
            "FATAL",
            "x: u64 = 0xffff_ffff_ffff_ffff; y: u64 = 2; print(\"%\\n\", x + y);",
            false,
            "",
            "arithmetic overflow computing 18446744073709551615 + 2 as u64",
        ),
        (
            "in-range",
            "FATAL",
            "x: s16 = 32000; y: s16 = 767; a: u64 = 3; print(\"% %\\n\", x + y, a - 3);",
            true,
            "32767 0\n",
            "",
        ),
        (
            "no-aoc-block",
            "FATAL",
            "x: u8 = 250; y: u8 = 10; z: u8; #no_aoc { z = x + y; } print(\"%\\n\", z);",
            true,
            "4\n",
            "",
        ),
        (
            "no-aoc-loop",
            "FATAL",
            "x: u8 = 250; for 1..2 #no_aoc { x += 10; } print(\"%\\n\", x);",
            true,
            "14\n",
            "",
        ),
    ];

    for (name, mode, body, ok, stdout, stderr) in cases {
        let meta = dir.join(format!("{name}.jai"));

        std::fs::write(
            &meta,
            format!(
                r#"#import "Basic";
#import "Compiler";

SOURCE :: #string END
#import "Basic";
main :: () {{
    {body}
}}
END

#run {{
    set_build_options_dc(.{{do_output = false}});
    w := compiler_create_workspace("prog");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "{name}-prog";
    options.output_path = ".";
    options.arithmetic_overflow_check = .{mode};
    set_build_options(options, w);
    add_build_string(SOURCE, w);
}}
"#
            ),
        )
        .unwrap();
        let build = jaic!()
            .args(args)
            .arg(&meta)
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{name}: build failed: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = quiet_crash::quiet(&mut Command::new(exe_path(&dir, &format!("{name}-prog"))))
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&run.stderr);

        assert_eq!(
            run.status.success(),
            ok,
            "{name}: status {:?}\n{err}",
            run.status
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout), stdout, "{name}");
        assert!(err.contains(stderr), "{name}: stderr was {err:?}");

        if stderr.is_empty() {
            assert!(
                !err.contains("overflow"),
                "{name}: unexpected report {err:?}"
            );
        }
    }
}

/// Failing checks: (name, body of `main`, the report's line, its message).
const CHECK_CASES: [(&str, &str, u32, &str); 8] = [
    (
        "bounds",
        "a: [3] int;\n    i := 5 + a[0];\n    print(\"%\\n\", a[i]);",
        7,
        "array bounds check failed: index 5 is outside an array of 3 elements",
    ),
    (
        "cast",
        "w := 300 + get_command_line_arguments().count;\n    c := cast(u8) w;\n    print(\"%\\n\", c);",
        6,
        "cast of 301 to `u8` overflows",
    ),
    (
        "cast_high_bit",
        "w := ~cast(u64) (get_command_line_arguments().count - 1);\n    c := cast(s64) w;\n    print(\"%\\n\", c);",
        6,
        "cast of 18446744073709551615 to `s64` overflows",
    ),
    (
        "switch",
        "c := cast(Color) (6 + get_command_line_arguments().count);\n    if #complete c == {\n        case .RED; print(\"red\\n\");\n        case .GREEN; print(\"green\\n\");\n    }",
        6,
        "no case of the `#complete` switch matches its value, 7",
    ),
    (
        "divide",
        "z := get_command_line_arguments().count - 1;\n    print(\"%\\n\", 7 / z);",
        6,
        "integer division by zero",
    ),
    (
        "null_read",
        "p: *int;\n    v := p.*;\n    print(\"%\\n\", v);",
        6,
        "null pointer dereference: read through a null pointer",
    ),
    (
        "null_member",
        "p: *Pair;\n    v := p.b;\n    print(\"%\\n\", v);",
        6,
        "null pointer dereference: read at address 0x8, just past null (a member of a null struct pointer?)",
    ),
    (
        "null_member_write",
        "p: *Pair;\n    p.b = 3;\n    print(\"%\\n\", p);",
        6,
        "null pointer dereference: write at address 0x8, just past null (a member of a null struct pointer?)",
    ),
];

/// The indices a view whose count is negative is read at, one on each side of its data.
pub(crate) const NEGATIVE_COUNT_INDICES: [i64; 2] = [2, -2];

/// A program that reads `view[index]` of a view whose count is -1. With the checks off the read
/// lands in `data`, and the program prints it.
pub(crate) fn negative_count_program(index: i64) -> String {
    format!(
        "#import \"Basic\";\nmain :: () {{\n    data: [8] u8 = .[1, 2, 3, 4, 5, 6, 7, 8];\n    \
         view: [] u8;\n    view.data = *data[4];\n    view.count = -1;\n    index := {index};\n    \
         print(\"read %\\n\", view[index]);\n}}\n"
    )
}

/// What a failing run of [`negative_count_program`] reports.
pub(crate) fn negative_count_report(index: i64) -> String {
    format!("array bounds check failed: index {index} is outside an array of -1 elements")
}

/// A view whose count is negative fails the bounds check at every index, the same way under the
/// interpreter and every backend. A build without runtime checks reads through it.
#[test]
fn a_negative_count_fails_every_index() {
    let dir = TempDir::new("native-negative-count");
    let mut builds: Vec<&[&str]> = vec![&[], &["-O2"]];

    if jaic_cranelift::supports(jaic::target::Target::host()) {
        builds.push(&["-backend", "cranelift"]);
    }

    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        builds.push(&["-backend", "direct"]);
    }

    for index in NEGATIVE_COUNT_INDICES {
        let name = format!(
            "negative{}",
            index.unsigned_abs() + u64::from(index < 0) * 10
        );
        let source = dir.join(format!("{name}.jai"));

        std::fs::write(&source, negative_count_program(index)).unwrap();
        let report = negative_count_report(index);
        let interpreted = jaic!()
            .arg(&source)
            .arg("-interp")
            .current_dir(dir.path())
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&interpreted.stderr);

        assert!(!interpreted.status.success(), "-interp, index {index}");
        assert!(err.contains(&report), "-interp, index {index}: {err:?}");

        for args in &builds {
            let checked = build_and_run_with(&source, &dir, &name, args).unwrap();
            let err = String::from_utf8_lossy(&checked.stderr);

            assert!(!checked.status.success(), "{args:?}, index {index}: {err}");
            assert!(
                err.contains(&format!("{name}.jai:8: error: {report}\n")),
                "{args:?}, index {index}: {err:?}"
            );

            let mut unchecked = args.to_vec();

            unchecked.push("-no_runtime_checks");
            let ran = build_and_run_with(&source, &dir, &name, &unchecked).unwrap();

            assert!(ran.status.success(), "{unchecked:?}, index {index}");
            assert_eq!(
                String::from_utf8_lossy(&ran.stdout),
                format!("read {}\n", 5 + index),
                "{unchecked:?}, index {index}"
            );
        }
    }
}

/// Writes the check case `name` with `body` as its `main` to `dir`.
fn write_check_case(dir: &TempDir, name: &str, body: &str) -> std::path::PathBuf {
    let source = dir.join(format!("{name}.jai"));

    std::fs::write(
        &source,
        format!("#import \"Basic\";\nColor :: enum {{ RED; GREEN; }}\nPair :: struct {{ a: int; b: int; }}\nmain :: () {{\n    {body}\n}}\n"),
    )
    .unwrap();
    source
}

/// Our own code generator reports each failed check exactly as Cranelift does: the same
/// message, the file spelled the same way (`jaic::display_path`), the same output and exit
/// status. x86-64 runs here; arm64 under `qemu-aarch64` with the cross C library.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn failed_checks_match_cranelift_with_direct() {
    checks_match_cranelift(&[("x86_64-linux-gnu", &[]), ("aarch64-linux-gnu", &[])]);
}

/// Each `CHECK_CASES` program built for each target with Cranelift and with direct, run, and
/// compared; `(target, cases left out)`.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn checks_match_cranelift(targets: &[(&str, &[&str])]) {
    let dir = TempDir::new("native-checks-match");
    let runner = |target: &str, exe: &std::path::Path| match target {
        "aarch64-linux-gnu" => {
            let mut qemu = Command::new("qemu-aarch64");

            qemu.args(["-L", "/usr/aarch64-linux-gnu"]).arg(exe);
            qemu
        }
        _ => Command::new(exe),
    };

    assert!(
        Command::new("qemu-aarch64")
            .arg("--version")
            .output()
            .is_ok()
            && std::path::Path::new("/usr/aarch64-linux-gnu/lib").is_dir(),
        "arm64 runs need qemu-aarch64 and the arm64 C library \
         (Debian: `apt install qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`)"
    );

    for &(target, left_out) in targets {
        for (name, body, line, _) in CHECK_CASES {
            if left_out.contains(&name) {
                continue;
            }

            let source = write_check_case(&dir, name, body);
            let mut runs = Vec::new();

            for backend in ["cranelift", "direct"] {
                let exe = dir.join(format!("{name}-{target}-{backend}"));
                let build = jaic!()
                    .args(["-backend", backend, "-target", target, "-exe"])
                    .arg(&exe)
                    .arg(&source)
                    .current_dir(dir.path())
                    .output()
                    .unwrap();

                assert!(
                    build.status.success(),
                    "{name} for {target} with {backend}: {}",
                    String::from_utf8_lossy(&build.stderr)
                );

                let run = quiet_crash::quiet(&mut runner(target, &exe))
                    .output()
                    .unwrap();

                runs.push((
                    run.status.code(),
                    String::from_utf8_lossy(&run.stdout).into_owned(),
                    String::from_utf8_lossy(&run.stderr).into_owned(),
                ));
            }

            assert!(
                runs[0]
                    .2
                    .starts_with(&format!("{name}.jai:{line}: error: ")),
                "{name} for {target}: Cranelift's report {:?}",
                runs[0].2
            );
            assert_eq!(
                runs[0], runs[1],
                "{name} for {target}: Cranelift, then direct"
            );
        }
    }
}

/// A failed check in a built executable says what failed and where (through `Runtime_Support`'s
/// `runtime_support_check_failed`), with the interpreter's wording, before it stops.
#[test]
fn failed_checks_say_what_and_where() {
    failed_checks_say_what_and_where_with(&[]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`).
#[test]
fn failed_checks_say_what_and_where_with_direct() {
    failed_checks_say_what_and_where_with(&["-backend", "direct"]);
}

/// An `#asm` divide is the processor's: a zero divisor stops the program with its fault, though
/// nothing reads the quotient, optimized or not.
fn assert_asm_divide_faults(dir: &TempDir, args: &[&str]) {
    let source = dir.join("asm_divide.jai");

    std::fs::write(
        &source,
        "divisor: u64;\nmain :: () {\n    hi: u64 = 0;\n    lo: u64 = 7;\n    d := divisor;\n    #asm { div hi, lo, d; }\n}\n",
    )
    .unwrap();

    let optimized = args
        .is_empty()
        .then_some(("asm_divide_optimized", Some("-o")));

    for (name, level) in [("asm_divide", None)].into_iter().chain(optimized) {
        let all: Vec<&str> = args.iter().copied().chain(level).collect();
        let output = build_and_run_with(&source, dir, name, &all).unwrap();

        assert!(!output.status.success(), "{name}: ran to the end");
    }
}

/// [`failed_checks_say_what_and_where`] with the extra `jaic` arguments `args`.
fn failed_checks_say_what_and_where_with(args: &[&str]) {
    let dir = TempDir::new(&format!("native-checks{}", args.join("")));

    for (name, body, line, message) in CHECK_CASES {
        let source = write_check_case(&dir, name, body);
        let output = build_and_run_with(&source, &dir, name, args).unwrap();
        let err = String::from_utf8_lossy(&output.stderr);

        assert!(!output.status.success(), "{name}: ran to the end\n{err}");
        assert!(
            err.contains(&format!("{name}.jai:{line}: error: {message}\n")),
            "{name}: stderr was {err:?}"
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{name}");
    }

    // The case is an x86 block, which only an x86-64 build holds.
    if cfg!(target_arch = "x86_64") {
        assert_asm_divide_faults(&dir, args);
    }

    // .NONFATAL reports a warning and goes on with the low bits.
    let meta = dir.join("nonfatal.jai");

    std::fs::write(
        &meta,
        r#"#import "Compiler";

SOURCE :: #string END
#import "Basic";
main :: () {
    w := 300 + get_command_line_arguments().count;
    print("%\n", cast(u8) w);
}
END

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("prog");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "nonfatal-prog";
    options.output_path = ".";
    options.cast_bounds_check = .NONFATAL;
    set_build_options(options, w);
    add_build_string(SOURCE, w);
}
"#,
    )
    .unwrap();
    let build = jaic!()
        .args(args)
        .arg(&meta)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "nonfatal: build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(exe_path(&dir, "nonfatal-prog"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&run.stderr);

    assert!(run.status.success(), "nonfatal: {err}");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "45\n");
    assert!(
        err.contains(":4: warning: cast of 301 to `u8` overflows\n"),
        "nonfatal: stderr was {err:?}"
    );
}

/// A pointer that passed a null check stays checked only while nothing can have changed it:
/// storing to its variable, or writing it through an address, brings the check back, and a check
/// on one side of a branch says nothing after the branches meet. Every case behaves the same in
/// the interpreter and in native code at `-O0` and `-O2`.
#[test]
fn null_checks_skipped_after_a_check_still_catch_changes() {
    null_checks_with(&[("-O0", &["-O0"]), ("-O2", &["-O2"])]);
}

/// The same with our own code generator, which writes unoptimized code only.
#[test]
fn null_checks_skipped_after_a_check_still_catch_changes_with_direct() {
    null_checks_with(&[("direct", &["-backend", "direct"])]);
}

/// [`null_checks_skipped_after_a_check_still_catch_changes`] for the native builds `builds`
/// (a label and the extra `jaic` arguments).
fn null_checks_with(builds: &[(&str, &[&str])]) {
    let dir = TempDir::new("native-null-elision");
    // (name, body of main, the failing line (0: runs to the end), stdout)
    let cases: [(&str, &str, u32, &str); 11] = [
        (
            "fields",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    v := p.a + p.b + p.a + p.b;\n    print(\"%\\n\", v);",
            0,
            "6\n",
        ),
        (
            "store_nulls_the_variable",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    v := p.a;\n    p = null;\n    w := p.b;\n    print(\"%\\n\", v + w);",
            8,
            "",
        ),
        (
            "copy_keeps_the_old_pointer",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    q := p;\n    v := p.a;\n    p = null;\n    w := q.b;\n    z := p.a;\n    print(\"%\\n\", v + w + z);",
            10,
            "",
        ),
        (
            "written_through_its_address",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    v := p.a;\n    pp := *p;\n    pp.* = null;\n    w := p.b;\n    print(\"%\\n\", v + w);",
            9,
            "",
        ),
        (
            "nulled_in_a_loop",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    sum := 0;\n    for 0..2 {\n        sum += p.a;\n        if it == 1 p = null;\n    }\n    print(\"%\\n\", sum);",
            8,
            "",
        ),
        (
            "offset_from_a_nulled_pointer",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    v := p.a;\n    p = null;\n    w := p.a + p.b;\n    print(\"%\\n\", v + w);",
            8,
            "",
        ),
        (
            "nulled_on_one_side_of_a_branch",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    flag := x.a == 1;\n    v := 0;\n    if flag { v = p.a; p = null; } else { v = p.b; }\n    w := p.a;\n    print(\"%\\n\", v + w);",
            9,
            "",
        ),
        (
            "kept_on_both_sides_of_a_branch",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    flag := x.a == 1;\n    v := p.a;\n    if flag { v += p.b; } else { v += p.a; }\n    w := p.b;\n    print(\"%\\n\", v + w);",
            0,
            "5\n",
        ),
        (
            "checked_on_a_branch_not_taken",
            "x := Pair.{a = 1, b = 2};\n    p: *Pair;\n    flag := x.a == 2;\n    if flag { v := p.a; print(\"%\\n\", v); }\n    w := p.b;\n    print(\"%\\n\", w);",
            8,
            "",
        ),
        (
            "nulled_in_a_loop_with_a_branch",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    sum := 0;\n    for 0..3 {\n        if sum >= 0 { sum += p.a; } else { sum += p.b; }\n        if it == 1 p = null;\n    }\n    print(\"%\\n\", sum);",
            8,
            "",
        ),
        (
            "kept_through_a_loop",
            "x := Pair.{a = 1, b = 2};\n    p := *x;\n    sum := p.a;\n    for 0..3 {\n        if it == 1 { sum += p.b; } else { sum += p.a; }\n    }\n    print(\"%\\n\", sum);",
            0,
            "6\n",
        ),
    ];

    for (name, body, line, stdout) in cases {
        let source = dir.join(format!("{name}.jai"));

        std::fs::write(
            &source,
            format!("#import \"Basic\";\nPair :: struct {{ a: int; b: int; }}\nmain :: () {{\n    {body}\n}}\n"),
        )
        .unwrap();

        let interpreted = jaic!()
            .arg(&source)
            .arg("-interp")
            .current_dir(&dir)
            .output()
            .unwrap();
        let mut outputs = vec![("interp", interpreted)];

        for &(label, args) in builds {
            outputs.push((
                label,
                build_and_run_with(&source, &dir, &format!("{name}{label}"), args).unwrap(),
            ));
        }

        for (backend, output) in outputs {
            let err = String::from_utf8_lossy(&output.stderr);

            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                stdout,
                "{name} ({backend})"
            );

            if line == 0 {
                assert!(output.status.success(), "{name} ({backend}): failed\n{err}");
            } else {
                assert!(
                    !output.status.success(),
                    "{name} ({backend}): ran to the end\n{err}"
                );
                assert!(
                    err.contains(&format!("{name}.jai:{line}:"))
                        && err.contains("error")
                        && err.contains("null pointer dereference"),
                    "{name} ({backend}): stderr was {err:?}"
                );
            }
        }
    }
}

/// Window programs using Simp's automatic GL context creation type-check for every desktop
/// OS (the GLX/WGL paths cannot run here, but they must keep compiling).
#[test]
fn simp_window_program_checks_on_desktop_oses() {
    let source = repo_root().join("stdlib/Simp/tests/window-program.jai");

    for os in ["linux", "windows", "macos"] {
        let output = jaic!()
            .arg("-check")
            .arg(&source)
            .args(["-os", os])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{os}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
