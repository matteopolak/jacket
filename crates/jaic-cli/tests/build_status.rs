//! The build status (`jaic::progress`): `Compiling`/`Finished` lines and, on a terminal, a status
//! line redrawn in place. `JAIC_PROGRESS` stands in for the terminal test, since a test's stderr
//! is a pipe.
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

fn scratch(name: &str, source: &str) -> TempDir {
    let dir = TempDir::new(&format!("build-status-{name}"));

    std::fs::write(dir.join("hello.jai"), source).unwrap();
    dir
}

const HELLO: &str = "#import \"Basic\";\nmain :: () { print(\"hi\\n\"); }\n";

fn jaic(dir: &Path, progress: Option<&str>, args: &[&str]) -> Output {
    run(test_support::jaic!(), dir, progress, args)
}

/// `command` run in `dir` with `args`, the progress mode `progress`, and no project around it.
fn run(mut command: Command, dir: &Path, progress: Option<&str>, args: &[&str]) -> Output {
    command.args(args).current_dir(dir);
    command
        .env_remove("JAIC_PROGRESS")
        .env_remove("JACKET_PROJECT");

    if let Some(mode) = progress {
        command.env("JAIC_PROGRESS", mode);
    }

    let output = command.output().unwrap();

    assert!(
        output.status.success(),
        "{:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

/// Standard error as its shape: the header as `> name`, a phase row as its label (a note after
/// the time is kept, without versions), the verdict without its time, and the `toolchain` row
/// (which depends on how the test's jaic was started) dropped. Times and shares are left out, and
/// so is the `unaccounted` row, which only a slow or loaded machine produces.
fn stderr(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);

    text.lines()
        .filter(|line| {
            let row = line.trim_start();

            ![
                "toolchain",
                "compile-time code",
                "prepare output",
                "load backend",
                "debug info",
                "unaccounted",
            ]
            .iter()
            .any(|label| row.starts_with(label))
        })
        .map(|line| {
            if line.starts_with("> ") {
                return line.split("  ").next().unwrap().to_string();
            }

            if let Some(at) = line.rfind(" in ").filter(|_| line.starts_with("+ ")) {
                return line[..at].to_string();
            }

            if let Some(path) = line.trim_start().strip_prefix("running ") {
                return format!("  running {}", path.trim());
            }

            if let Some(row) = line.strip_prefix("  ") {
                let label = row[..row.len().min(18)].trim_end().to_string();

                return match label.as_str() {
                    "codegen" => format!("  {label} {}", note(row)),
                    "output" => format!("  {label} {}", row[18..].trim()),
                    _ => format!("  {label}"),
                };
            }

            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first word of the backend a `codegen` row names (`cranelift`, `llvm`).
fn note(row: &str) -> String {
    test_support::status::backend(&format!("  {row}"))
        .and_then(|backend| backend.split_whitespace().next().map(str::to_string))
        .unwrap_or_default()
}

#[test]
fn a_pipe_gets_no_status() {
    let dir = scratch("pipe", HELLO);

    for args in [
        &["hello.jai", "-check"][..],
        &["hello.jai"],
        &["hello.jai", "-interp"],
    ] {
        assert_eq!(stderr(&jaic(&dir, None, args)), "", "{args:?}");
    }
}

#[test]
fn plain_lines_have_no_control_codes() {
    let dir = scratch("plain", HELLO);
    // Cranelift writes unoptimized builds except on arm64 Windows and MinGW
    // ([Cranelift backend](docs/maintainers/native/cranelift-backend.md)).
    let backend = if cfg!(all(
        windows,
        any(target_arch = "aarch64", target_env = "gnu")
    )) {
        "llvm"
    } else {
        "cranelift"
    };
    let output_name = if cfg!(windows) {
        "hello.exe"
    } else {
        "hello"
    };
    let build = |profile: &str, backend: &str| {
        format!(
            "> hello\n  front end\n  codegen {backend}\n  link\n  output {output_name}\n+ built {profile}"
        )
    };
    let cases: [(&[&str], String); 4] = [
        (
            &["hello.jai", "-check"],
            "> hello\n  front end\n+ checked".into(),
        ),
        (&["hello.jai"], build("debug [unoptimized]", backend)),
        (&["hello.jai", "-o"], build("optimized", "llvm")),
        (
            &["hello.jai", "-interp"],
            "> hello\n  front end\n+ compiled\n  running hello.jai".into(),
        ),
    ];

    for (args, expected) in cases {
        // Unflagged: the rows name the backend jaic chooses itself.
        let unflagged = test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"));
        let output = run(unflagged, &dir, Some("plain"), args);

        assert_eq!(stderr(&output), expected, "{args:?}");
        assert!(!output.stderr.contains(&0x1b), "{args:?}");
    }
}

#[test]
fn quiet_turns_the_status_off() {
    let dir = scratch("quiet", HELLO);

    for flag in ["-quiet", "--quiet"] {
        let output = jaic(&dir, Some("live"), &["hello.jai", "-check", flag]);

        assert_eq!(stderr(&output), "", "{flag}");
    }
}

#[test]
fn a_failed_compile_ends_with_a_failed_verdict_before_its_diagnostics() {
    let dir = scratch("failed", "main :: () { x: int = \"no\"; }\n");
    let output = test_support::jaic!()
        .args(["hello.jai", "-check"])
        .current_dir(&dir)
        .env("JAIC_PROGRESS", "plain")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let text = String::from_utf8_lossy(&output.stderr);
    let verdict = text.find("x failed in front end after ").expect(&text);
    let error = text.find("error").expect(&text);

    assert!(text.starts_with("> hello  "), "{text}");
    assert!(!text.contains("+ checked"), "{text}");
    assert!(
        verdict < error,
        "diagnostics print after the verdict: {text}"
    );
    assert!(
        text[verdict..].lines().next().unwrap().ends_with("1 error"),
        "{text}"
    );
}

/// An error in a program a build file builds is counted on the verdict and printed after it,
/// as an error in the file given on the command line is.
#[test]
fn an_error_in_a_workspace_is_counted_and_printed_after_the_verdict() {
    let dir = TempDir::new("build-status-workspace-error");

    std::fs::write(
        dir.join("build.jai"),
        "#import \"Compiler\";\nbuild :: () {\n    set_build_options_dc(.{ do_output = false });\n    w := compiler_create_workspace(\"program\");\n    add_build_file(\"main.jai\", w);\n}\n#run build();\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), "main :: () { x: int = \"no\"; }\n").unwrap();
    let output = test_support::jaic!()
        .args(["build.jai"])
        .current_dir(&dir)
        .env("JAIC_PROGRESS", "plain")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    let verdict = text.find("x failed in ").expect(&text);
    let error = text.find("error[").expect(&text);

    assert!(
        verdict < error,
        "diagnostics print after the verdict: {text}"
    );
    assert!(
        text[verdict..].lines().next().unwrap().ends_with("1 error"),
        "{text}"
    );
}

/// A warning found as the build runs is counted on the verdict and printed after it.
#[test]
fn warnings_print_after_the_verdict() {
    let dir = scratch(
        "warning",
        "main :: () { low: u8 = 1; _wide := cast(u16) low << 8; }\n",
    );
    let output = jaic(&dir, Some("plain"), &["hello.jai", "-check"]);
    let text = String::from_utf8_lossy(&output.stderr);
    let verdict = text.find("+ checked in ").expect(&text);
    let warning = text.find("warning").expect(&text);

    assert!(verdict < warning, "{text}");
    assert!(
        text[verdict..]
            .lines()
            .next()
            .unwrap()
            .ends_with("1 warning"),
        "{text}"
    );
}

/// `text` without the codes that move the cursor up and erase (`ESC [ n A`, `ESC [ J`,
/// `ESC [ K`): what the status writes before the output it steps aside for.
fn without_erasing(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;

    while let Some(at) = rest.find("\x1b[") {
        out.push_str(&rest[..at]);
        let code = &rest[at + 2..];
        let end = code
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(code.len());

        if let Some('A' | 'J' | 'K') = code[end..].chars().next() {
            rest = &code[end + 1..];
        } else {
            out.push_str("\x1b[");
            rest = code;
        }
    }

    out.push_str(rest);
    out
}

/// A slow `#run` shows on the live line, and what it prints is never on the same line: as
/// a terminal shows it, the text after the last carriage return of its line is the text alone.
#[test]
fn live_status_steps_aside_for_output() {
    let dir = scratch(
        "live",
        "#import \"Basic\";\n\
         main :: () {}\n\
         #run { sleep_milliseconds(700); print(\"from run\\n\", to_standard_error = true); sleep_milliseconds(700); }\n",
    );
    let output = jaic(&dir, Some("live"), &["hello.jai", "-check"]);
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(text.starts_with("\x1b[1m> hello\x1b[0m  "), "{text:?}");
    assert!(text.contains("running compile-time code"), "{text:?}");
    let printed = text
        .split('\n')
        .find(|line| line.contains("from run"))
        .expect("the #run's output");
    let shown = printed.rsplit('\r').next().unwrap();

    assert_eq!(without_erasing(shown), "from run", "{text:?}");
    let last = text.trim_end_matches('\n').rsplit('\n').next().unwrap();
    let last = without_erasing(last.rsplit('\r').next().unwrap());

    assert!(last.starts_with("\x1b[32m+\x1b[0m checked in "), "{text:?}");
}

/// Where the program's output is not relayed (here standard error is a pipe, with the live status
/// forced on), the line goes down before every foreign call, so a shell the `#run` starts steps
/// aside for it too.
#[cfg(unix)]
#[test]
fn live_status_steps_aside_for_a_child_process() {
    let dir = scratch(
        "child",
        "#import \"Basic\";\n\
         libc :: #system_library \"libc\";\n\
         system :: (command: *u8) -> s32 #foreign libc;\n\
         main :: () {}\n\
         #run { sleep_milliseconds(700); system(\"echo from child 1>&2\"); sleep_milliseconds(700); }\n",
    );
    let output = jaic(&dir, Some("live"), &["hello.jai", "-check"]);
    let text = String::from_utf8_lossy(&output.stderr);
    let printed = text
        .split('\n')
        .find(|line| line.contains("from child"))
        .expect("the child's output");
    let shown = printed.rsplit('\r').next().unwrap();

    assert_eq!(without_erasing(shown), "from child", "{text:?}");
}

/// The verdict names the build that wrote the output: a workspace the build file made and
/// optimized is optimized, whatever the command line asked for.
#[test]
fn the_verdict_names_the_optimization_of_the_workspace_that_wrote_the_output() {
    let dir = TempDir::new("build-status-workspace-optimized");

    std::fs::write(
        dir.join("build.jai"),
        "#import \"Compiler\";\nbuild :: () {\n    set_build_options_dc(.{ do_output = false });\n    w := compiler_create_workspace(\"program\");\n    options := get_build_options(w);\n    options.output_executable_name = \"program\";\n    set_optimization(*options, .VERY_OPTIMIZED);\n    set_build_options(options, w);\n    add_build_file(\"main.jai\", w);\n}\n#run build();\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), HELLO).unwrap();
    let output = jaic(&dir, Some("plain"), &["build.jai"]);
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(text.contains("+ built optimized in "), "{text}");
    assert!(!text.contains("[unoptimized]"), "{text}");
}

/// The same when the build file links the objects itself (`use_custom_link_command`).
#[cfg(unix)]
#[test]
fn the_verdict_names_the_optimization_of_a_workspace_linked_by_the_build_file() {
    let dir = TempDir::new("build-status-custom-link");

    std::fs::write(
        dir.join("build.jai"),
        r#"#import "Basic";
#import "Compiler";
#import "Process";
#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_executable_name = "program";
    options.use_custom_link_command = true;
    set_optimization(*options, .VERY_OPTIMIZED);
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;
            if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND {
                args: [..] string;
                array_add(*args, "cc", "-o", phase.executable_name);
                array_add(*args, ..phase.compiler_generated_object_files);
                array_add(*args, ..phase.system_libraries);
                array_add(*args, ..phase.user_libraries);
                result := run_command(..args);
                phase.linker_exit_code = result.exit_code;
                compiler_custom_link_command_is_complete(w);
            }
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
}
"#,
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), HELLO).unwrap();
    let output = jaic(&dir, Some("plain"), &["build.jai"]);
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(text.contains("+ built optimized in "), "{text}");
}

/// A build program that creates a workspace and runs a program: the summary has a `programs run`
/// row naming the program (and how many others ran) in the build program's group, beside its
/// `compile` and `run`, so the wait is not left in a residual.
#[test]
fn programs_a_build_script_runs_are_named_in_the_summary() {
    let dir = TempDir::new("build-status-programs");
    // A program that takes a moment, which the row names, and one that ends at once.
    let (slow, quick, name) = if cfg!(windows) {
        (
            "\"ping.exe\", \"-n\", \"2\", \"127.0.0.1\"",
            "\"cmd.exe\", \"/c\", \"exit\", \"0\"",
            "ping (",
        )
    } else {
        ("\"/bin/sleep\", \"0.4\"", "\"/usr/bin/true\"", "sleep (")
    };

    std::fs::write(
        dir.join("build.jai"),
        format!(
            "#import \"Compiler\";\n#import \"Process\";\n\
             build :: () {{\n\
             \x20   set_build_options_dc(.{{ do_output = false }});\n\
             \x20   run_command({slow});\n\
             \x20   run_command({quick});\n\
             \x20   w := compiler_create_workspace(\"program\");\n\
             \x20   add_build_file(\"main.jai\", w);\n\
             }}\n\
             #run build();\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();

    let output = test_support::jaic!()
        .args(["build.jai", "-no_color"])
        .current_dir(&dir)
        .env("JAIC_PROGRESS", "plain")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    let row = |label: &str| {
        text.lines()
            .map(str::trim_start)
            .find(|line| line.starts_with(label))
    };
    let programs = row("programs run").unwrap_or_else(|| panic!("no programs row in {text}"));

    assert!(output.status.success(), "{text}");
    assert!(programs.contains(name), "{programs}\n{text}");
    assert!(programs.ends_with("1 more"), "{programs}\n{text}");
    // The build program is a group named for its file, with its compile, run and programs.
    assert!(
        row("build.jai").is_some_and(|line| line.ends_with("build script")),
        "{text}"
    );
    assert!(row("compile").is_some(), "{text}");
    assert!(row("run").is_some(), "{text}");
}

/// A build program that runs no program has no `programs run` row.
#[test]
fn a_build_script_that_runs_nothing_shows_no_programs_row() {
    let dir = TempDir::new("build-status-no-programs");

    std::fs::write(
        dir.join("build.jai"),
        "#import \"Compiler\";\nbuild :: () {\n    set_build_options_dc(.{ do_output = false });\n    w := compiler_create_workspace(\"program\");\n    add_build_file(\"main.jai\", w);\n}\n#run build();\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();

    let output = test_support::jaic!()
        .args(["build.jai", "-no_color"])
        .current_dir(&dir)
        .env("JAIC_PROGRESS", "plain")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{text}");
    assert!(!text.contains("programs run"), "{text}");
}

/// Seconds in a summary's time column: `1.23 s`, `412 ms` or `4.2 ms`.
#[cfg(unix)]
fn time_of(text: &str) -> Option<f64> {
    let words: Vec<&str> = text.split_whitespace().collect();

    words.windows(2).find_map(|pair| {
        let number: f64 = pair[0].parse().ok()?;

        match pair[1] {
            "s" => Some(number),
            "ms" => Some(number / 1000.0),
            _ => None,
        }
    })
}

/// What a build program does after its workspace has finished (`compiler_end_intercept`) is
/// part of the build: the program it runs there is a `programs run` row, and the rows add up to
/// the build's wall time.
#[cfg(unix)]
#[test]
fn what_a_build_script_does_after_its_workspace_finished_is_in_the_rows() {
    let dir = TempDir::new("build-status-tail");

    std::fs::write(
        dir.join("build.jai"),
        r#"#import "Compiler";
#import "Process";
build :: () {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_executable_name = "program";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
    run_command("/bin/sleep", "0.8");
}
#run,stallable build();
"#,
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();

    let output = test_support::jaic!()
        .args(["build.jai", "-no_color"])
        .current_dir(&dir)
        .env("JAIC_PROGRESS", "plain")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{text}");

    let rows: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("  ") && !l.starts_with("    ") && l.contains('%'))
        .collect();
    let programs = text
        .lines()
        .find(|l| l.trim_start().starts_with("programs run"))
        .unwrap_or_else(|| panic!("no programs row in {text}"));
    let total = text
        .lines()
        .find_map(|l| l.split(" in ").nth(1).and_then(time_of))
        .unwrap_or_else(|| panic!("no total in {text}"));
    let shown: f64 = rows.iter().filter_map(|row| time_of(row)).sum();

    assert!(programs.contains("sleep ("), "{programs}\n{text}");
    // The program ran for most of the build, so most of the build is in the rows: the groups'
    // totals and whatever is left over (`unaccounted`).
    assert!(shown >= total * 0.8, "{shown} of {total} s:\n{text}");
    assert!(shown <= total * 1.05, "{shown} of {total} s:\n{text}");
}
