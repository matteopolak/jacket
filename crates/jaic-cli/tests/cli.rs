//! Command-line behavior of the `jaic` binary that is not about native code generation.
use std::path::Path;
use std::process::Command;

use test_support::TempDir;
#[cfg(target_os = "macos")]
use test_support::toolchain;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

/// A native library may require the OS main thread without exposing Cocoa names.
#[cfg(target_os = "macos")]
#[test]
fn native_root_foreign_calls_route_without_symbol_name_hints() {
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

    std::fs::write(&source, "lib :: #library \"main-route-probe\";\nprobe :: () -> s32 #foreign lib \"root_thread_probe\";\nmain :: () { exit(cast(s32) ifx probe() == 1 then 0 else 1); }\n#import \"Basic\";\n").unwrap();
    let output = Command::new(JAIC)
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
        let output = Command::new(JAIC)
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

    assert_eq!(run(&[]), "0\n");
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
// rules: ext.1 ext.3 ext.4 ext.8 ext.9 ext.17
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
        let output = Command::new(JAIC)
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
            "#jaic_type expects a name",
        ),
    ] {
        let source = dir.join(format!("{name}.jai"));

        std::fs::write(&source, text).unwrap();
        let output = Command::new(JAIC)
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
        let output = Command::new(JAIC)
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
        let output = Command::new(JAIC)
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
// rules: plugin.1 plugin.2 plugin.7 plugin.9 plugin.10
#[test]
fn plug_hooks_a_plugin_into_check() {
    let dir = TempDir::new("cli-plug");
    let source = test_support::plugin::write_program(&dir);
    let check = |extra: &[&str]| {
        Command::new(JAIC)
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

/// `-timings` of a build names the functions the backend spent the most time on, so a huge generated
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

    let output = Command::new(JAIC)
        .arg(&source)
        .arg("-quiet")
        .arg("-timings")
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

/// `-timings` prints one `jaic-timing: <phase> <seconds> <calls>` line per phase (read by
/// `tools/bench`) and one `jaic-alloc: <phase> <blocks> <bytes>` line; without it nothing is printed.
#[test]
fn timings_report_phases() {
    let dir = TempDir::new("cli-timings");
    let source = dir.join("timed.jai");

    std::fs::write(&source, "main :: () {}\nanswer :: #run 6 * 7;\n").unwrap();
    let stderr = |extra: &[&str]| {
        let output = Command::new(JAIC)
            .arg("-check")
            .arg(&source)
            .args(extra)
            .output()
            .unwrap();

        assert!(output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let report = stderr(&["-timings"]);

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
        Command::new(JAIC)
            .arg("-interp")
            .arg(source)
            .args(extra)
            .env("JAIC_MEMORY_LIMIT", "128M")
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
            stderr.contains("error[memory-limit]: memory limit of 128 MiB exceeded"),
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

    let mut child = Command::new(JAIC)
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
// rules: plugin.3 plugin.4 plugin.5 plugin.6 plugin.8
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
        Command::new(JAIC)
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
// rules: ctexec.6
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
    let output = Command::new(JAIC)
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

/// `jaic -check` only checks workspaces: one asking for an executable compiles, writes nothing
/// and gets a warning that points to `jaic`. `jaic -interp -no_workspace_output` skips the
/// output quietly. (`jaic` and plain `jaic -interp` write it:
/// `run_writes_workspace_output` in native.rs.)
// rules: ws.15 ws.17
#[test]
fn check_writes_no_workspace_output() {
    let dir = TempDir::new("cli-workspace-no-output");
    let source = dir.join("meta.jai");

    std::fs::write(&source, WORKSPACE_ASKING_FOR_OUTPUT).unwrap();

    for args in [&["-check"][..], &["-interp", "-no_workspace_output"][..]] {
        let output = Command::new(JAIC)
            .arg(args[0])
            .arg(&source)
            .args(&args[1..])
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{args:?}: {stderr}");
        let written: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|name| name.to_string_lossy().starts_with("target-prog"))
            .collect();

        assert!(written.is_empty(), "{args:?} wrote {written:?}");
        // `-check` says so, naming the command that would write it; the flag asked for silence.
        let warned = stderr.contains("target-prog") && stderr.contains("writes it");

        assert_eq!(warned, args[0] == "-check", "{args:?}: {stderr}");

        if args[0] == "-check" {
            assert!(
                stderr.contains(&format!(
                    "warning: `jaic -check` does not write target-prog (workspace `target` asks for an executable)\n\
                     help: `jaic {main}` (or `jaic {main} -interp`) writes it\n",
                    main = source.display()
                )),
                "{stderr}"
            );
        }
    }
}

/// A metaprogram whose workspace asks for an executable `target-prog` in the current directory.
const WORKSPACE_ASKING_FOR_OUTPUT: &str = r##"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "target-prog";
    options.output_path = ".";
    set_build_options(options, w);
    add_build_string("#import \"Basic\";\nmain :: () { print(\"built\\n\"); }\n", w);
}
"##;

/// The output path in the `-check` warning is shown relative to where jaic was started, and the
/// help names the main file as it was typed.
// rules: ws.17
#[test]
fn unwritten_workspace_output_names_the_path_and_the_command() {
    let dir = TempDir::new("cli-workspace-direct-run");

    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("libs/Greeting")).unwrap();
    std::fs::write(
        dir.join("libs/Greeting/module.jai"),
        "greeting :: () -> string { return \"hi\"; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.jai"),
        "#import \"Basic\";\n#import \"Greeting\";\nmain :: () { print(\"%\\n\", greeting()); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("first.jai"),
        r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("Build");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "game";
    options.output_path = "build";
    paths: [..] string;
    for options.import_path array_add(*paths, it);
    array_add(*paths, "libs");
    options.import_path = paths;
    set_build_options(options, w);
    add_build_file("src/main.jai", w);
}
"#,
    )
    .unwrap();
    let output = Command::new(JAIC)
        .args(["-check", "first.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            "warning: `jaic -check` does not write build/game (workspace `Build` asks for an executable)\n\
             help: `jaic first.jai` (or `jaic first.jai -interp`) writes it\n"
        ),
        "{stderr}"
    );
}

/// `-no_dce` type-checks module bodies nothing calls; by default only the program's own
/// unreferenced bodies are checked.
// rules: dce.2 dce.6 dce.8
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
        let output = Command::new(JAIC)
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
// rules: dce.13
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
        let output = Command::new(JAIC)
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
// rules: bo.1 bo.2 bo.3 bo.4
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
    let output = Command::new(JAIC)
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
// rules: bo.5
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
        let output = Command::new(JAIC)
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

/// `Default_Metaprogram` reads the Jai command-line options that map onto `Build_Options`
/// through its explicit build entry; unsupported old conveniences remain errors.
#[test]
fn default_metaprogram_options() {
    let dir = TempDir::new("cli-default-metaprogram");

    std::fs::write(
        dir.join("meta.jai"),
        "D :: #import \"Default_Metaprogram\";\n#run,stallable D.build();\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("hello.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hi\\n\"); }\n",
    )
    .unwrap();
    let run = |options: &[&str]| {
        Command::new(JAIC)
            .args(["meta.jai", "-", "-no_check"])
            .args(options)
            .arg("hello.jai")
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    let ok = run(&[
        "-quiet",
        "-no_color",
        "-no_dce",
        "-msvc_format",
        "-exe",
        "hello_x",
    ]);

    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let executable = dir.join(if cfg!(windows) {
        "hello_x.exe"
    } else {
        "hello_x"
    });
    let child = Command::new(executable).output().unwrap();

    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&child.stdout), "hi\n");

    for (options, message) in [
        (&["-bogus"][..], "Unknown option '-bogus'"),
        (&["-os", "plan9"][..], "Unknown option '-os'"),
        (&["-cpu", "mips"][..], "Unknown option '-cpu'"),
        (&["-no_output"][..], "Unknown option '-no_output'"),
    ] {
        let output = run(options);
        let stderr = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        assert!(
            !output.status.success() && stderr.contains(message),
            "{options:?}: {stderr}"
        );
    }

    let missing = Command::new(JAIC)
        .args(["-check", "meta.jai", "-", "-no_check", "-exe"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(!missing.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&missing.stdout),
            String::from_utf8_lossy(&missing.stderr)
        )
        .contains("Missing value after -exe")
    );
    let version = Command::new(JAIC)
        .args(["-check", "meta.jai", "-", "-no_check", "-version"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("Jacket"));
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
        Command::new(JAIC)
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
        Command::new(JAIC)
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
    let output = Command::new(JAIC)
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
        let output = Command::new(JAIC)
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
