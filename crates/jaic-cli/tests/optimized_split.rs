//! An optimized program divided into several modules before the optimizer (`-codegen_units`)
//! behaves like the same program built whole: calls and function pointers across modules, small
//! callees copied for inlining, globals read and written from different modules, and read-only
//! data and zero-filled defaults used from several places.
use std::process::Command;

use test_support::TempDir;
use test_support::jaic;

const SOURCE: &str = r#"#import "Basic";

Big :: struct { a: [512] s64; tag: s64; }

Op :: #type (s64) -> s64;

counter: s64;
history: [16] s64;
primes :: s64.[2, 3, 5, 7, 11, 13, 17, 19, 23, 29];
names :: string.["zero", "one", "two", "three"];
ops: [4] Op;

bump :: (n: s64) -> s64 { counter += n; return counter; }
twice :: (n: s64) -> s64 { return bump(n) + bump(n); }
square :: (n: s64) -> s64 { return n * n; }
negate :: (n: s64) -> s64 { return -n; }
identity :: (n: s64) -> s64 { return n; }

record :: (slot: s64, value: s64) { history[slot % history.count] = value; }

fib :: (n: s64) -> s64 { if n < 2 return n; return fib(n - 1) + fib(n - 2); }

make_big :: (tag: s64) -> Big { b: Big; b.tag = tag; return b; }

sum_big :: (b: Big) -> s64 {
    s := b.tag;
    for b.a s += it;
    return s;
}

apply_all :: (n: s64) -> s64 {
    total := 0;
    for op: ops total += op(n);
    return total;
}

prime_sum :: () -> s64 { s := 0; for primes s += it; return s; }

describe :: (i: s64) -> string { return names[i % names.count]; }

main :: () {
    ops[0] = square; ops[1] = negate; ops[2] = identity; ops[3] = twice;
    print("apply %\n", apply_all(7));
    print("counter %\n", counter);
    for 0..40 record(it, fib(it % 15));
    sum := 0;
    for history sum = sum * 3 + it;
    print("history %\n", sum);
    print("primes %\n", prime_sum());
    print("big %\n", sum_big(make_big(5)));
    print("name %\n", describe(6));
}
"#;

const EXPECTED: &str = "apply 70\ncounter 14\nhistory 34379605\nprimes 129\nbig 5\nname two\n";

fn build_and_run(units: &str, level: &str) -> String {
    let dir = TempDir::new(&format!("optimized-split-{units}{level}"));

    std::fs::write(dir.join("main.jai"), SOURCE).unwrap();
    let exe = dir.join(if cfg!(windows) {
        "out.exe"
    } else {
        "out"
    });
    let build = jaic!()
        // Only LLVM divides a build into modules, at `-O0` too.
        .args(["main.jai", level, "-backend", "llvm", "-exe"])
        .arg(&exe)
        .args(["-codegen_units", units])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success());
    String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n")
}

#[test]
fn modules_divided_before_the_optimizer_match_a_whole_build() {
    let whole = build_and_run("1", "-O2");

    assert_eq!(whole, EXPECTED);
    assert_eq!(build_and_run("1", "-O0"), EXPECTED);

    for units in ["2", "3", "5"] {
        assert_eq!(build_and_run(units, "-O2"), whole, "{units} modules, -O2");
    }

    assert_eq!(build_and_run("3", "-O1"), whole, "3 modules, -O1");
}

/// A driver whose callees (each called once) would together outgrow the optimizer's reach
/// (`partition::inline_cuts`): the largest are kept out of it, and the program still computes the
/// same result as an unoptimized build.
fn driver_source() -> String {
    let mut src = String::from("#import \"Basic\";\n\n");

    for k in 0..60 {
        src += &format!("step_{k} :: (x: s64) -> s64 {{\n    for 0..3 {{\n");

        for j in 0..40 {
            src += &format!("        x = x * 31 + {};\n", k * 40 + j);
        }

        src += "    }\n    return x;\n}\n\n";
    }

    src += "drive :: (x: s64) -> s64 {\n";

    for k in 0..60 {
        src += &format!("    x = step_{k}(x) % 1000003;\n");
    }

    src += "    return x;\n}\n\nmain :: () { print(\"%\\n\", drive(7)); }\n";
    src
}

#[test]
fn a_function_that_would_absorb_its_callees_keeps_the_largest_out() {
    let dir = TempDir::new("optimized-inline-cap");

    std::fs::write(dir.join("main.jai"), driver_source()).unwrap();
    let build = |level: &str, exe: &str, ir: Option<&str>| {
        let mut cmd = jaic!();

        cmd.args(["-backend", "llvm"]);

        cmd.args(["main.jai", level, "-exe", exe]);

        if let Some(ir) = ir {
            cmd.args(["-emit_ir", ir]);
        }

        let out = cmd.current_dir(&dir).output().unwrap();

        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let run = Command::new(dir.join(exe)).output().unwrap();

        assert!(run.status.success());
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n")
    };
    let unoptimized = build("-O0", "o0", Some("o0.ll"));
    let optimized = build("-O2", "o2", Some("o2.ll"));

    assert_eq!(optimized, unoptimized);
    // `noinline` sits in an attribute group (`attributes #3 = { ... }`) that a definition names.
    let kept_out = |file: &str| {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        let groups: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("attributes #") && l.contains("noinline"))
            .filter_map(|l| l.strip_prefix("attributes ")?.split(' ').next())
            .collect();

        text.lines()
            .filter(|l| l.starts_with("define") && l.contains("@step_"))
            .filter(|l| groups.iter().any(|g| l.contains(&format!(" {g} "))))
            .count()
    };

    assert_eq!(kept_out("o0.ll"), 0);
    assert!(kept_out("o2.ll") > 0);
}

/// Code that runs only on failure (`@Cold` procedures, the check reporter, and what only they
/// reach) is built in a module of its own without optimization. Failures still report through it:
/// a failed `assert` prints its message and a failed null check traps.
#[test]
fn failure_paths_work_from_the_unoptimized_module() {
    let source = r#"#import "Basic";

report :: (code: s64) -> bool { print("reported %\n", code); return true; } @Cold

main :: () {
    args := get_command_line_arguments();
    if args.count > 1 && args[1] == "cold" report(7);
    if args.count > 1 && args[1] == "assert" assert(args.count == 0, "bad %", args.count);
    if args.count > 1 && args[1] == "null" { p: *s64; p.* = 1; }
    print("done\n");
}
"#;
    let dir = TempDir::new("optimized-cold");

    std::fs::write(dir.join("main.jai"), source).unwrap();
    let exe = dir.join(if cfg!(windows) {
        "out.exe"
    } else {
        "out"
    });
    let build = jaic!()
        .args(["main.jai", "-O2", "-exe"])
        .arg(&exe)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = |arg: &str| Command::new(&exe).arg(arg).output().unwrap();
    let ok = run("none");

    assert!(ok.status.success());
    assert_eq!(
        String::from_utf8_lossy(&ok.stdout).replace("\r\n", "\n"),
        "done\n"
    );
    let cold = run("cold");

    assert!(cold.status.success());
    assert!(String::from_utf8_lossy(&cold.stdout).contains("reported 7"));
    let failed = run("assert");

    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("assertion failed: bad 2"));
    let null = run("null");

    assert!(!null.status.success());
}

/// How a program is divided into modules decides what is inlined where, so the division must not
/// follow the number of threads: a program builds to the same bytes on every machine.
#[test]
fn a_program_builds_to_the_same_bytes_with_one_and_eight_threads() {
    let dir = TempDir::new("llvm-threads");
    let source = test_support::repo::path("examples/basics/main.jai");

    for level in ["-O0", "-O2"] {
        // The same path each time: a debug build records it.
        let exe = dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));
        let build = |threads: &str| {
            let out = jaic!()
                .args(["-backend", "llvm", level, "-quiet", "-threads", threads])
                .arg("-exe")
                .arg(&exe)
                .arg(&source)
                .output()
                .unwrap();

            assert!(
                out.status.success(),
                "{level}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            std::fs::read(&exe).unwrap()
        };

        assert!(build("1") == build("8"), "{level}");
    }
}
