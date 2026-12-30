//! Command-line behavior of the `jaic` binary that is not about native code generation.
use std::path::Path;

use test_support::TempDir;
#[cfg(target_os = "macos")]
use test_support::toolchain;

/// A native library that links a UI framework is called on the OS main thread without its
/// procedure names saying anything about Cocoa; one that links none is called on the worker.
#[cfg(target_os = "macos")]
#[test]
fn native_root_foreign_calls_route_without_symbol_name_hints() {
    main_thread_probe(&["-framework", "AppKit"], 1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_native_library_without_a_ui_framework_is_called_on_the_worker() {
    main_thread_probe(&[], 0);
}

/// Builds a library whose `root_thread_probe` says whether it runs on the main thread, with the
/// extra `link` arguments, and checks that a program calling it sees `expected`.
#[cfg(target_os = "macos")]
fn main_thread_probe(link: &[&str], expected: i32) {
    if !toolchain::require_all(&["clang"]) {
        return;
    }

    let dir = TempDir::new("native-main-route");
    let provider = dir.join("provider.c");

    std::fs::write(
        &provider,
        "#include <pthread.h>\nint root_thread_probe(void) { return pthread_main_np(); }\n",
    )
    .unwrap();
    let library = dir.join("libmain-route-probe.dylib");
    let built = toolchain::command("clang")
        .args(["-dynamiclib", "-Wall", "-Wextra", "-Werror"])
        .args(link)
        .arg(&provider)
        .arg("-o")
        .arg(&library)
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let source = dir.join("main.jai");

    std::fs::write(&source, format!("lib :: #library \"main-route-probe\";\nprobe :: () -> s32 #foreign lib \"root_thread_probe\";\nmain :: () {{ exit(cast(s32) ifx probe() == {expected} then 0 else 1); }}\n#import \"Basic\";\n")).unwrap();
    let output = test_support::jaic!()
        .arg(&source)
        .arg("-interp")
        .env("JAIC_NATIVE_LIBS", &dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{:?}: {}{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `-interp` runs a program from its main file's folder, so `PWD` says where jaic was started,
/// from a shell that sets it or not (`cmd` and PowerShell do not).
#[test]
fn an_interpreted_program_learns_where_jaic_was_started() {
    let program = TempDir::new("cli-pwd-program");
    let started = TempDir::new("cli-pwd-started");
    let source = program.join("pwd.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         #import \"Extensions/System\";\n\
         main :: () { print(\"%\\n\", environment_variable(\"PWD\")); }\n",
    )
    .unwrap();

    for stale in [None, Some("/somewhere/else")] {
        let mut command = test_support::jaic!();

        command.arg("-interp").arg(&source).current_dir(&*started);

        match stale {
            Some(value) => command.env("PWD", value),
            None => command.env_remove("PWD"),
        };

        let output = command.output().unwrap();
        let printed = String::from_utf8_lossy(&output.stdout).trim().to_string();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            std::fs::canonicalize(&printed).unwrap(),
            std::fs::canonicalize(&*started).unwrap(),
            "PWD was {printed:?}"
        );
    }
}

/// `jaic file.jai -interp -- args` hands the arguments to the program; `-` arguments still go to
/// the metaprogram, up to a `--`.
#[test]
fn run_passes_program_arguments() {
    let dir = TempDir::new("cli-run-args");
    let source = dir.join("args.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         main :: () {\n\
         \x20   args := get_command_line_arguments();\n\
         \x20   for args if it_index > 0 print(\"[%]\", it);\n\
         \x20   print(\"%\\n\", args.count);\n\
         }\n",
    )
    .unwrap();
    let run = |extra: &[&str]| {
        let output = test_support::jaic!()
            .arg("-interp")
            .arg(&source)
            .args(extra)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    // A Windows program always has its own name as the first argument.
    assert_eq!(
        run(&[]),
        if cfg!(windows) {
            "1\n"
        } else {
            "0\n"
        }
    );
    assert_eq!(run(&["--", "a", "b c"]), "[a][b c]3\n");
    assert_eq!(run(&["-", "meta", "--", "x"]), "[x]2\n");
    // Windows programs read their arguments again from the command line; they must still see
    // these exactly, not `jaic`'s own command line.
    assert_eq!(
        run(&["--", "", r#"q"uote"#, r"c:\dir\", r"tail\\", "two  spaces"]),
        "[][q\"uote][c:\\dir\\][tail\\\\][two  spaces]6\n"
    );
}

/// `#jaic_type long_double` on targets whose C `long double` is wider than float64: the
/// interpreter's soft-float runs x87 (`x86_64-linux-gnu`, `x86_64-apple-darwin`) and binary128
/// (`aarch64-linux-gnu`, `wasm32`) arithmetic whatever the host. `#jaic_type` rejects names it
/// does not know.
#[test]
fn long_double_extension_on_wide_targets() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/compiler/native/c-long-double/libm-calls.jai");

    for target in [
        "x86_64-linux-gnu",
        "x86_64-apple-darwin",
        "aarch64-linux-gnu",
        "wasm32-unknown-unknown",
    ] {
        let output = test_support::jaic!()
            .arg("-interp")
            .arg(&source)
            .args(["-target", target])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "ok wide\n",
            "{target}"
        );
    }

    let dir = TempDir::new("cli-long-double");

    for (name, text, message) in [
        (
            "unknown_name",
            "T :: #jaic_type quad_float;\nmain :: () { x: T; }\n",
            "unknown jaic extension type `quad_float`",
        ),
        (
            "no_name",
            "T :: #jaic_type;\nmain :: () { x: T; }\n",
            "`#jaic_type` expects a name",
        ),
    ] {
        let source = dir.join(format!("{name}.jai"));

        std::fs::write(&source, text).unwrap();
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .output()
            .unwrap();

        assert!(!output.status.success(), "{name}");
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(stderr.contains(message), "{name}: {stderr}");
    }

    // A wide long double through C varargs is passed like a fixed one (tests/compiler/native/c-long-double
    // runs it); here only that it compiles for each wide target.
    let source = dir.join("varargs.jai");

    std::fs::write(
        &source,
        "Long_Double :: #jaic_type long_double;\n\
         libc :: #system_library \"libc\";\n\
         printf :: (fmt: *u8, args: ..Any) -> s32 #foreign libc;\n\
         main :: () { x: Long_Double = 2.5; printf(\"%Lf\\n\", x, x); }\n",
    )
    .unwrap();

    for target in [
        "x86_64-linux-gnu",
        "aarch64-linux-gnu",
        "wasm32-unknown-unknown",
    ] {
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .args(["-target", target])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // On a wide target, narrowing to float64 needs a cast and `%` / bit operations are not
    // defined.
    for (name, body, message) in [
        (
            "narrowing",
            "x: Long_Double = 7; f: float64 = x;",
            "expected `float64`, found `long_double`",
        ),
        (
            "remainder",
            "x: Long_Double = 7; y := x % 2;",
            "operator % is not defined for long_double",
        ),
        (
            "bit_and",
            "x: Long_Double = 7; y := x & x;",
            "operator & is not defined for long_double",
        ),
    ] {
        let source = dir.join(format!("wide_{name}.jai"));

        std::fs::write(
            &source,
            format!("Long_Double :: #jaic_type long_double;\nmain :: () {{ {body} }}\n"),
        )
        .unwrap();
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .args(["-target", "x86_64-linux-gnu"])
            .output()
            .unwrap();

        assert!(!output.status.success(), "{name}");
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(stderr.contains(message), "{name}: {stderr}");
    }
}

/// `+Name` compiles the program in a workspace with the plugin's hooks; the arguments after it
/// go to the plugin (`-interp` is in `plugin_interp.rs`).
#[test]
fn plug_hooks_a_plugin_into_check() {
    let dir = TempDir::new("cli-plug");
    let source = test_support::plugin::write_program(&dir);
    let check = |extra: &[&str]| {
        test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .args(extra)
            .output()
            .unwrap()
    };
    let output = check(&["+Echo_Plugin", "-shout"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "LOUD finished, typechecked: true\n"
    );
    // Without the plugin the program does not compile; a refused option fails the build.
    assert!(!check(&[]).status.success());
    assert!(!check(&["+Echo_Plugin", "-refuse"]).status.success());
    // An unknown option without plugins is a usage error.
    assert_eq!(check(&["-shout"]).status.code(), Some(2));
}

/// `-timings_raw` of a build names the functions the backend spent the most time on, so a huge generated
/// function shows up without a profiler: `jaic-slow-function: <seconds> <IR instructions> <name>`.
#[test]
fn timings_name_the_slowest_functions() {
    let dir = TempDir::new("cli-timings-functions");
    let source = dir.join("slow.jai");

    std::fs::write(
        &source,
        "helper :: (n: s64) -> s64 { return n * 2 + 1; }\nmain :: () { x := helper(21); if x == 0 then return; }\n",
    )
    .unwrap();

    // Unflagged: the stages are those of the backend jaic chooses itself.
    let output = test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"))
        .arg(&source)
        .arg("-verbose")
        .arg("-timings_raw")
        .arg("-exe")
        .arg(dir.join("slow"))
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(output.status.success(), "{report}");

    let lines: Vec<&str> = report
        .lines()
        .filter(|l| l.starts_with("jaic-slow-function: "))
        .collect();

    // Where `direct` cannot write this build jaic chooses LLVM, which times no functions.
    let chose_direct = report
        .lines()
        .any(|l| l.split_whitespace().eq(["backend", "direct"]));

    if !chose_direct {
        assert!(
            report.contains("(fallback:") && lines.is_empty(),
            "{report}"
        );
        test_support::toolchain::skip("jaic does not choose direct for this host");

        return;
    }

    assert!(!lines.is_empty(), "no slow function lines in {report}");

    for line in &lines {
        let fields: Vec<&str> = line.splitn(4, ' ').collect();

        assert!(
            fields[1].parse::<f64>().is_ok()
                && fields[2].parse::<u64>().is_ok()
                && !fields[3].is_empty(),
            "{line}"
        );
    }

    // Slowest first.
    let seconds: Vec<f64> = lines
        .iter()
        .map(|l| l.split(' ').nth(1).unwrap().parse().unwrap())
        .collect();

    assert!(seconds.is_sorted_by(|a, b| a >= b), "{report}");
}

/// `-timings_raw` prints one `jaic-timing: <phase> <seconds> <calls>` line per phase (read by
/// `tools/bench`) and one `jaic-alloc: <phase> <blocks> <bytes>` line; without it nothing is printed.
#[test]
fn timings_report_phases() {
    let dir = TempDir::new("cli-timings");
    let source = dir.join("timed.jai");

    std::fs::write(&source, "main :: () {}\nanswer :: #run sum(3);\nsum :: (n: int) -> int { t := 0; for 1..n t += it; return t; }\n").unwrap();
    let stderr = |extra: &[&str]| {
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .args(extra)
            .output()
            .unwrap();

        assert!(output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let report = stderr(&["-timings_raw"]);

    for phase in ["front end", "workspaces", "total"] {
        let line = report
            .lines()
            .find(|l| l.starts_with(&format!("jaic-timing: {phase} ")))
            .unwrap_or_else(|| panic!("no {phase} line in {report}"));
        let fields: Vec<&str> = line.rsplitn(3, ' ').collect();

        assert!(
            fields[1].parse::<f64>().is_ok() && fields[0] == "1",
            "{line}"
        );
    }

    // Compile-time execution is its own phase: the `#run` above is at least one call.
    let line = report
        .lines()
        .find(|l| l.starts_with("jaic-timing: interp "))
        .unwrap_or_else(|| panic!("no interp line in {report}"));
    let fields: Vec<&str> = line.rsplitn(3, ' ').collect();

    assert!(
        fields[1].parse::<f64>().is_ok() && fields[0].parse::<u64>().is_ok_and(|n| n >= 1),
        "{line}"
    );

    // The same phases report what Rust code allocated: blocks, then bytes. `bodies` is what
    // lowering procedure bodies took of it.
    for phase in ["front end", "bodies", "total"] {
        let line = report
            .lines()
            .find(|l| l.starts_with(&format!("jaic-alloc: {phase} ")))
            .unwrap_or_else(|| panic!("no {phase} allocation line in {report}"));
        let fields: Vec<&str> = line.rsplitn(3, ' ').collect();

        assert!(
            fields[0].parse::<u64>().is_ok_and(|bytes| bytes > 0)
                && fields[1].parse::<u64>().is_ok_and(|blocks| blocks > 0),
            "{line}"
        );
    }

    assert!(!stderr(&[]).contains("jaic-timing"));
    assert!(!stderr(&[]).contains("jaic-alloc"));
    // A check writes nothing, so it reports no backend input.
    assert!(!report.contains("jaic-codegen-input"), "{report}");
}

/// A build prints a row per phase with its time and share of the build, and the shares add up to
/// about 100. The `jaic-timing:` lines are `-timings_raw`'s.
#[test]
fn phase_rows_say_where_the_time_went() {
    let dir = TempDir::new("cli-timings-summary");
    let source = dir.join("timed.jai");

    std::fs::write(&source, "main :: () {}\nanswer :: #run sum(3);\nsum :: (n: int) -> int { t := 0; for 1..n t += it; return t; }\n").unwrap();
    let stderr = |flag: &str| {
        let output = test_support::jaic!()
            .arg(&source)
            .args(["-exe", dir.join("timed").to_str().unwrap(), flag])
            .env("JAIC_PROGRESS", "plain")
            .output()
            .unwrap();

        assert!(output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let summary = stderr("-no_color");
    let shares: Vec<u32> = summary
        .lines()
        .filter(|l| l.starts_with("  ") && !l.starts_with("    "))
        .filter_map(|l| {
            let at = l.find('%')?;
            let digits: String = l[..at]
                .chars()
                .rev()
                .take_while(char::is_ascii_digit)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();

            digits.parse().ok()
        })
        .collect();

    assert!(
        summary.lines().any(|l| l.starts_with("  front end ")),
        "{summary}"
    );
    assert!(
        summary.lines().any(|l| l.starts_with("  codegen ")),
        "{summary}"
    );
    assert!(
        (95..=105).contains(&shares.iter().sum::<u32>()),
        "{shares:?}\n{summary}"
    );
    assert!(!summary.contains("jaic-timing"), "{summary}");
}

/// A build's `-timings_raw` report says what the backend was given (functions, then IR
/// instructions) and how long its stages took, among them building its IR and writing the
/// object.
#[test]
fn timings_report_codegen_input() {
    let dir = TempDir::new("cli-timings-codegen");
    let source = dir.join("built.jai");

    std::fs::write(&source, "main :: () {}\n").unwrap();
    // Unflagged: the stages are those of the backend jaic chooses itself.
    let output = test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"))
        .arg(&source)
        .arg("-timings_raw")
        .arg("-exe")
        .arg(dir.join("built"))
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{report}");
    let line = report
        .lines()
        .find(|l| l.starts_with("jaic-codegen-input: "))
        .unwrap_or_else(|| panic!("no codegen input line in {report}"));
    let fields: Vec<u64> = line["jaic-codegen-input: ".len()..]
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect();

    assert!(
        fields.len() == 2 && fields[0] >= 1 && fields[1] >= fields[0],
        "{line}"
    );

    let stages: Vec<Vec<&str>> = report
        .lines()
        .filter_map(|l| l.strip_prefix("jaic-codegen-stage: "))
        .map(|l| l.split(' ').collect())
        .collect();

    // `direct` lowers straight to machine code: it has no IR to build first.
    for stage in ["emit", "unit"] {
        assert!(
            stages.iter().any(|s| s[0] == stage),
            "no {stage} stage in {report}"
        );
    }

    for fields in stages {
        let span: f64 = fields[1].parse().unwrap();
        let summed: f64 = fields[2].parse().unwrap();
        let calls: u64 = fields[3].parse().unwrap();

        assert!(
            fields.len() == 4 && span >= 0.0 && summed >= 0.0 && calls >= 1,
            "{fields:?}"
        );
    }
}

/// `JAIC_MEMORY_LIMIT` stops a run whose allocations cross it, whether the memory is the
/// program's heap at run time (`alloc` reaches C `malloc`), the interpreter's at compile time
/// (`#run`) or the sandbox heap (`-os wasm`), and leaves a program under it alone.
#[test]
fn memory_limit_stops_unbounded_allocation() {
    let dir = TempDir::new("cli-memory-limit");
    let grow = "grow :: () -> int {\n\
                \x20   total := 0;\n\
                \x20   while true { p := alloc(1 << 20); memset(p, 1, 1 << 20); total += 1; }\n\
                \x20   return total;\n\
                }\n";
    let runtime = dir.join("runtime.jai");

    std::fs::write(
        &runtime,
        format!("#import \"Basic\";\n{grow}main :: () {{ print(\"%\\n\", grow()); }}\n"),
    )
    .unwrap();
    let compile_time = dir.join("compile_time.jai");

    std::fs::write(
        &compile_time,
        format!(
            "#import \"Basic\";\n{grow}N :: #run grow();\nmain :: () {{ print(\"%\\n\", N); }}\n"
        ),
    )
    .unwrap();
    let small = dir.join("small.jai");

    std::fs::write(
        &small,
        "#import \"Basic\";\n\
         main :: () { a: [..] int; for 1..10000 array_add(*a, it); print(\"%\\n\", a.count); }\n",
    )
    .unwrap();
    let run = |source: &Path, extra: &[&str]| {
        test_support::jaic!()
            .arg("-interp")
            .arg(source)
            .args(extra)
            .env("JAIC_MEMORY_LIMIT", "256M")
            .output()
            .unwrap()
    };

    for (source, extra) in [
        (&runtime, &[][..]),
        (&compile_time, &[][..]),
        (&runtime, &["-os", "wasm"][..]),
    ] {
        let output = run(source, extra);
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert_eq!(
            output.status.code(),
            Some(120),
            "{} {extra:?}: {stderr}",
            source.display()
        );
        assert!(
            stderr.contains("error[memory-limit]: memory limit of 256 MiB exceeded"),
            "{stderr}"
        );
    }

    let output = run(&small, &[]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "10000\n");
}

/// Without `JAIC_MEMORY_LIMIT`, compile-time code that asks for more memory than the machine has
/// stops with the memory-limit error at once, instead of growing until the system swaps.
#[test]
fn compile_time_allocation_past_physical_memory_stops_without_a_limit() {
    let dir = TempDir::new("cli-memory-default");
    let source = dir.join("huge.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#run { a := NewArray(1000000000000, int); };\nmain :: () {}\n",
    )
    .unwrap();

    let mut child = test_support::jaic!()
        .arg("-check")
        .arg(&source)
        .env_remove("JAIC_MEMORY_LIMIT")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();

    // A broken limit makes jaic fill memory, so it is stopped after a few seconds, not waited on.
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(10) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("jaic kept allocating past physical memory");
        }

        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(120), "{stderr}");
    assert!(stderr.contains("error[memory-limit]"), "{stderr}");
}

/// A plugin that prints each hook as it is called, tagged with its module parameter.
const ORDER_PLUGIN: &str = r#"#module_parameters(TAG := "default");
#import "Basic";
#import "Compiler";
get_plugin :: () -> *Metaprogram_Plugin {
    p := New(Metaprogram_Plugin);
    p.init = (p: *Metaprogram_Plugin, options: [] string) -> bool {
        print("% init %\n", TAG, options);
        return true;
    };
    p.before_intercept = (p: *Metaprogram_Plugin, flags: *Intercept_Flags) {
        print("% before_intercept\n", TAG);
    };
    p.add_source = (p: *Metaprogram_Plugin) {
        print("% add_source\n", TAG);
    };
    p.finish = (p: *Metaprogram_Plugin) {
        print("% finish\n", TAG);
    };
    p.shutdown = (p: *Metaprogram_Plugin) {
        print("% shutdown\n", TAG);
    };
    return p;
}
"#;

/// Hook order, repeated `+Name` plugins with module parameters and each its own options, jaic's
/// own options before the first plugin, and a failing program under a plugin.
#[test]
fn plug_hook_order_parameters_and_failures() {
    let dir = TempDir::new("cli-plug-order");

    std::fs::create_dir_all(dir.join("modules/Order_Plugin")).unwrap();
    std::fs::write(dir.join("modules/Order_Plugin/module.jai"), ORDER_PLUGIN).unwrap();
    let good = dir.join("good.jai");

    std::fs::write(
        &good,
        "#import \"Basic\";\nmain :: () { print(\"ran\\n\"); }\n",
    )
    .unwrap();
    let bad = dir.join("bad.jai");

    std::fs::write(&bad, "main :: () { x: int = \"no\"; }\n").unwrap();
    let check = |source: &Path, extra: &[&str]| {
        test_support::jaic!()
            .arg("-check")
            .arg(source)
            .args(extra)
            .output()
            .unwrap()
    };
    let stdout = |output: &std::process::Output| {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(
        stdout(&check(&good, &["+Order_Plugin"])),
        "default init []\ndefault before_intercept\ndefault add_source\n\
         default finish\ndefault shutdown\n"
    );
    assert_eq!(
        stdout(&check(
            &good,
            &[
                "+Order_Plugin(TAG=\"one\")",
                "-x",
                "y",
                "+Order_Plugin(TAG=\"two\")",
                "-z",
            ],
        )),
        "one init [\"-x\", \"y\"]\ntwo init [\"-z\"]\n\
         one before_intercept\ntwo before_intercept\none add_source\ntwo add_source\n\
         one finish\ntwo finish\none shutdown\ntwo shutdown\n"
    );
    // Options before the first plugin are jaic's; the same options after it are the plugin's.
    let before = stdout(&check(&good, &["-I", "elsewhere", "+Order_Plugin", "-x"]));

    assert!(before.starts_with("default init [\"-x\"]\n"), "{before}");
    let after = stdout(&check(
        &good,
        &["+Order_Plugin", "-x", "-I", "elsewhere", "y"],
    ));

    assert!(
        after.starts_with("default init [\"-x\", \"-I\", \"elsewhere\", \"y\"]\n"),
        "{after}"
    );
    // A program that fails to compile under a plugin still fails the command.
    let failed = check(&bad, &["+Order_Plugin"]);

    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("type mismatch"));
}

/// `print` inside `#run` writes to stdout during compilation, before anything `main` prints,
/// even when the `#run` is written after `main`.
#[test]
fn compile_time_print_precedes_program_output() {
    let dir = TempDir::new("cli-compile-time-print");
    let source = dir.join("order.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         main :: () { print(\"runtime\\n\"); }\n\
         #run print(\"compile time\\n\");\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .arg("-interp")
        .arg(&source)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "compile time\nruntime\n"
    );
}

/// What `#run` prints reaches stdout when only checking, for a target whose compile-time code runs in the
/// sandbox (32-bit CPUs and WebAssembly) as for any other.
#[test]
fn compile_time_print_reaches_stdout_when_checking_a_32_bit_target() {
    let dir = TempDir::new("cli-check-print-32");
    let source = dir.join("print.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#run print(\"computed at compile time\\n\");\n",
    )
    .unwrap();

    for target in ["i686-unknown-linux-gnu", "wasm32-wasi"] {
        let output = test_support::jaic!()
            .arg(&source)
            .args(["-quiet", "-check", "-target", target])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "computed at compile time\n",
            "{target}"
        );
    }
}

/// `-no_dce` type-checks module bodies nothing calls; by default only the program's own
/// unreferenced bodies are checked.
#[test]
fn dead_code_elimination_flag() {
    let dir = TempDir::new("cli-no-dce");

    std::fs::create_dir_all(dir.join("modules/Stale")).unwrap();
    std::fs::write(
        dir.join("modules/Stale/module.jai"),
        "used :: () -> int { return 1; }\nstale :: () { missing_in_stale_module(); }\n",
    )
    .unwrap();
    let clean = dir.join("clean.jai");

    std::fs::write(&clean, "#import \"Stale\";\nmain :: () { used(); }\n").unwrap();
    let dirty = dir.join("dirty.jai");

    std::fs::write(
        &dirty,
        "#import \"Stale\";\nunused :: () { missing_in_program(); }\nmain :: () { used(); }\n",
    )
    .unwrap();
    let check = |source: &Path, extra: &[&str]| {
        let output = test_support::jaic!()
            .arg("-check")
            .arg(source)
            .args(extra)
            .current_dir(&dir)
            .output()
            .unwrap();

        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let (ok, stderr) = check(&clean, &[]);

    assert!(ok, "{stderr}");
    let (ok, stderr) = check(&clean, &["-no_dce"]);

    assert!(
        !ok && stderr.contains("missing_in_stale_module"),
        "{stderr}"
    );
    let (ok, stderr) = check(&dirty, &[]);

    assert!(!ok && stderr.contains("missing_in_program"), "{stderr}");
}

/// A struct constant nothing uses is checked after its struct is laid out, so it can name the
/// struct's members, also in a struct declared inside another struct.
#[test]
fn unreferenced_struct_constant_names_a_member() {
    let dir = TempDir::new("cli-struct-constant");
    let source = dir.join("padded.jai");

    std::fs::write(
        &source,
        "Group :: struct {\n    Padded :: struct {\n        using info: Info;\n        \
         SIZE :: #run align_forward(size_of(type_of(info)), 64);\n        \
         padding: [SIZE - size_of(Info)] u8;\n    }\n    Info :: struct { a: int; }\n}\n\
         align_forward :: (n: int, a: int) -> int { return (n + a - 1) / a * a; }\n\
         main :: () {}\n",
    )
    .unwrap();

    for extra in [&[][..], &["-no_dce"][..]] {
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .args(extra)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{extra:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// SKIP_ intercept flags leave those kinds out of TYPECHECKED messages; `ERROR_CONTINUABLE` lets
/// the metaprogram go on but fails the build.
#[test]
fn intercept_flags_and_continuable_reports_are_preserved() {
    let dir = TempDir::new("cli-build-options-reported");
    let source = dir.join("meta.jai");

    std::fs::write(
        &source,
        r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("prog");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    options.backend = .LLVM;
    options.use_natvis_compatible_types = false;
    options.text_output_flags = 0;
    options.enable_bytecode_inliner = true;
    options.llvm_options.command_line = .[];
    set_optimization(*options, .OPTIMIZED_SMALL);
    set_build_options(options, w);
    set_build_options(options, w);
    compiler_begin_intercept(w, .SKIP_DECLARATIONS | .SKIP_PROCEDURE_BODIES | .SKIP_OTHERS);
    add_build_string("main :: () { x := 1; } S :: struct { a: int; }", w);
    totals: [5] s64;
    user_headers, user_structs: s64;
    while true {
        message := compiler_wait_for_message();
        if message.kind == .TYPECHECKED {
            tc := cast(*Message_Typechecked) message;
            totals[0] += tc.declarations.count;
            totals[1] += tc.procedure_headers.count;
            totals[2] += tc.procedure_bodies.count;
            totals[3] += tc.structs.count;
            totals[4] += tc.all.count;
            assert(tc.declarations.count == 0 && tc.procedure_bodies.count == 0 && tc.others.count == 0);
            assert(tc.all.count == tc.procedure_headers.count + tc.structs.count);
            for header: tc.procedure_headers if header.expression.name == "main" user_headers += 1;
            for structure: tc.structs if structure.expression.defined_type.name == "S" user_structs += 1;
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
    assert(user_headers == 1 && user_structs == 1);
    assert(totals[1] >= user_headers && totals[3] >= user_structs);
    assert(totals[4] == totals[1] + totals[3]);
    print("% % % % %\n", totals[0], user_headers, totals[2], user_structs, user_headers + user_structs);
    compiler_report("continuing", mode = .ERROR_CONTINUABLE);
    print("still running\n");
}
"#,
    )
    .unwrap();
    let output = test_support::jaic!()
        .arg("-check")
        .arg("meta.jai")
        .current_dir(&dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stdout, "0 1 0 1 2\nstill running\n", "{stderr}");
    // Locations name the file as jaic resolved it.
    let lines: Vec<&str> = stderr
        .lines()
        .map(|line| {
            line.rsplit_once("/meta.jai:")
                .map_or(line, |(_, rest)| rest)
                .splitn(3, ':')
                .nth(2)
                .unwrap_or(line)
                .trim()
        })
        .collect();
    let expected = ["error: continuing"];

    assert_eq!(lines, expected, "{stderr}");
}

/// What jaic cannot do stops the metaprogram with an error instead of building something else.
#[test]
fn unsupported_compiler_requests_are_errors() {
    let dir = TempDir::new("cli-compiler-unsupported");
    let cases = [
        (
            "raw-llvm-options",
            "options := get_build_options(w); options.llvm_options.command_line = .[\"-x\"]; set_build_options(options, w);",
            "raw LLVM command-line options are unavailable",
        ),
        (
            "os",
            "options := get_build_options(w); options.os_target = .PS5; set_build_options(options, w);",
            "jaic cannot build for `os_target = .PS5`",
        ),
        (
            "value",
            "options := get_build_options(w); options.cast_bounds_check = xx 3; set_build_options(options, w);",
            "`cast_bounds_check` has no value 3",
        ),
        (
            "scope",
            "add_build_string(\"x :: 1;\", w, #code { y := 2; });",
            "add_build_string: Code scope must belong to the running workspace",
        ),
        (
            "segment",
            "add_global_data(.[1, 2], .USER_SEGMENT);",
            "add_global_data: invalid user segment handle for this workspace",
        ),
        (
            "table",
            "get_runtime_info(w);",
            "get_type_table: that workspace has nothing compiled yet",
        ),
        (
            "table-new",
            "get_type_table(w);",
            "get_type_table: that workspace has nothing compiled yet",
        ),
        (
            "link",
            "compiler_custom_link_command_is_complete(w);",
            "workspace is not waiting for custom linking",
        ),
    ];

    for (name, body, message) in cases {
        let source = dir.join(format!("{name}.jai"));

        std::fs::write(
            &source,
            format!(
                "#import \"Compiler\";\n#run {{\n    set_build_options_dc(.{{do_output = false}});\n    \
                 w := compiler_create_workspace(\"prog\");\n    {body}\n}}\n"
            ),
        )
        .unwrap();
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(
            !output.status.success() && stderr.contains(message),
            "{name}: {stderr}"
        );
    }
}

/// `-add` code joins the target program and `-run` code runs at compile time, with `-check` and
/// `-interp` alike.
#[test]
fn add_and_run_strings_join_the_program() {
    let dir = TempDir::new("cli-add-run");
    let source = dir.join("added.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\nmain :: () { print(\"%\\n\", added); }\n",
    )
    .unwrap();
    let jaic = |extra: &[&str]| {
        test_support::jaic!()
            .arg(&source)
            .args(extra)
            .output()
            .unwrap()
    };
    let output = jaic(&[
        "-interp",
        "-add",
        "added :: 41 + 1;",
        "-run",
        "print(\"compile time\\n\")",
        "-run",
        "print(\"twice\\n\");",
    ]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "compile time\ntwice\n42\n"
    );
    // Without `-add` the program does not compile; `-check` runs the `-run` code too.
    assert!(!jaic(&["-check"]).status.success());
    let checked = jaic(&[
        "-check",
        "-add",
        "added :: 1;",
        "-run",
        "print(\"ran\\n\");",
    ]);

    assert!(checked.status.success());
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ran\n");

    // Code without its `;`, as `-run` takes it and the build of a `+Plugin` does, also when
    // a comment ends it.
    for code in ["added :: 42", "added :: 42 // the answer"] {
        let output = jaic(&["-interp", "-add", code, "-run", "print(\"ran\\n\") // why"]);

        assert!(
            output.status.success(),
            "{code}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "ran\n42\n");
    }

    // The option needs its code.
    let missing = jaic(&["-add"]);

    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("`-add` needs the code to add"));
}

/// Options may come before or after the file; `-quiet` leaves out warnings, `-verbose` says what
/// is being done, `-no_color` and `NO_COLOR` agree, and `-interp -- args` still passes arguments.
#[test]
fn options_around_the_file_and_chatter_levels() {
    let dir = TempDir::new("cli-chatter");
    let source = dir.join("warns.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\nmain :: () { print(\"% %\\n\", 1); }\n",
    )
    .unwrap();
    let jaic = |args: &[&str]| {
        test_support::jaic!()
            .args(args)
            .env_remove("FORCE_COLOR")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("JAIC_DIAGNOSTICS")
            .output()
            .unwrap()
    };
    let file = source.to_str().unwrap();
    let before = jaic(&["-check", file]);
    let after = jaic(&[file, "-check"]);

    assert!(before.status.success() && after.status.success());
    assert_eq!(before.stderr, after.stderr);
    assert!(
        String::from_utf8_lossy(&before.stderr).contains("warning"),
        "{}",
        String::from_utf8_lossy(&before.stderr)
    );
    let quiet = jaic(&[file, "-check", "-quiet"]);

    assert!(quiet.status.success());
    assert!(
        quiet.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&quiet.stderr)
    );
    let verbose = jaic(&[file, "-check", "-verbose"]);

    assert!(String::from_utf8_lossy(&verbose.stderr).contains("jaic: checking "));
    let interp = jaic(&[file, "-interp", "-quiet", "-", "meta", "--", "one"]);

    assert!(interp.status.success());
}

/// A `#library,system` that is not installed, such as a vendored library nobody built, still
/// names itself and says where it looked.
#[test]
fn missing_system_library_is_named() {
    let dir = TempDir::new("cli-missing-system-library");
    let source = dir.join("main.jai");

    std::fs::write(
        &source,
        "gp_missing :: #library,system \"jacket_missing_system_library\";\n\
         gp_call :: () -> s32 #foreign gp_missing \"gp_call\";\n\
         #run gp_call();\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .arg("-check")
        .arg(&source)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success());
    assert!(
        stderr.contains("library `jacket_missing_system_library` was not found"),
        "{stderr}"
    );
}

/// A foreign library declared under a source checkout's `stdlib/` that was never built (a plain
/// `cargo build`, as in #36) says to run `just build`; the same declaration elsewhere does not.
#[test]
fn missing_native_library_in_a_source_checkout_names_just_build() {
    let run = |name: &str, checkout: bool| {
        let dir = TempDir::new(name);

        std::fs::create_dir_all(dir.join("stdlib")).unwrap();

        if checkout {
            std::fs::write(dir.join("Justfile"), "").unwrap();
        }

        std::fs::write(
            dir.join("stdlib/helper.jai"),
            "gp_missing_library :: #library \"jacket_missing_native_library\";\n\
             gp_environment :: (name: *u8) -> *u8 #foreign gp_missing_library;\n",
        )
        .unwrap();
        let source = dir.join("main.jai");

        std::fs::write(
            &source,
            "#load \"stdlib/helper.jai\";\n#run gp_environment(\"PATH\");\n",
        )
        .unwrap();
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .output()
            .unwrap();

        assert!(!output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let hint = "builds the libraries the standard library binds with `just build`";
    let inside = run("cli-missing-native-checkout", true);

    assert!(
        inside.contains("foreign procedure `gp_environment` is not available here"),
        "{inside}"
    );
    assert!(inside.contains(hint), "{inside}");
    let outside = run("cli-missing-native-release", false);

    assert!(
        outside.contains("was not found or does not define it"),
        "{outside}"
    );
    assert!(!outside.contains("just build"), "{outside}");
}

/// A node made with `New` has the kind of its type, so a metaprogram can hand it back in a
/// modified procedure body.
#[test]
fn new_syntax_nodes_carry_their_kind() {
    let dir = TempDir::new("cli-new-node-kind");
    let source = dir.join("meta.jai");

    std::fs::write(
        &source,
        r#"#import "Basic";
#import "Compiler";
#run {
    insert := New(Code_Directive_Insert,, temp);
    block := New(Code_Block,, temp);
    declaration := New(Code_Declaration,, temp);
    cast_node := New(Code_Cast,, temp);
    ret := New(Code_Return,, temp);
    unary := New(Code_Unary_Operator,, temp);
    print("% % % % % %\n", insert.kind, block.kind, declaration.kind, cast_node.kind, ret.kind, unary.kind);
}
"#,
    )
    .unwrap();
    let output = test_support::jaic!()
        .arg("-check")
        .arg("meta.jai")
        .current_dir(&dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        stdout, "DIRECTIVE_INSERT BLOCK DECLARATION CAST RETURN UNARY_OPERATOR\n",
        "{stderr}"
    );
}

/// `-check_unused_in` reaches declarations of no module, the compiler's own among them.
#[test]
fn check_unused_in_names_a_folder_of_sources() {
    let dir = test_support::TempDir::new("cli-check-unused-in");

    std::fs::write(dir.join("a.jai"), "main :: () {}\n").unwrap();
    let output = test_support::jaic!()
        .args(["-check", "-check_unused_in", ".", "a.jai"])
        .current_dir(&*dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
