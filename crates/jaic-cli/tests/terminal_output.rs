//! What compile-time code writes to the terminal while the build status is up: every line
//! appears once, in order, never mixed with the status line, whichever way it was written; colours
//! and the window size reach the program; a program that prints nothing keeps the line up. The
//! build runs on a pseudo-terminal (on Windows, a pseudo-console). The relay there is a pipe: the
//! program finds no terminal, so the colour and window-size tests are Unix-only.
use std::path::Path;
use std::process::Command;
#[cfg(unix)]
use std::process::Stdio;
#[cfg(unix)]
use std::time::Duration;

use test_support::TempDir;
#[cfg(unix)]
use test_support::terminal::run_with_stdout;
use test_support::terminal::{Run, Size, run_on_terminal, screen};
#[cfg(unix)]
use test_support::toolchain;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

/// The text the live line shows while compile-time code runs.
const LIVE: &str = "running compile-time code";

/// The first lines of a program that calls C: `system`, `printf`, `write`.
#[cfg(unix)]
const LIBC: &str = r#"#import "Basic";
#import "Process";
libc :: #system_library "libc";
system :: (command: *u8) -> s32 #foreign libc;
printf :: (format: *u8, args: ..Any) -> s32 #foreign libc;
write :: (fd: s32, bytes: *u8, count: u64) -> s64 #foreign libc;
main :: () {}
"#;

#[cfg(windows)]
const LIBC: &str = r#"#import "Basic";
#import "Process";
libc :: #system_library "libc";
system :: (command: *u8) -> s32 #foreign libc;
printf :: (format: *u8, args: ..Any) -> s32 #foreign libc;
write :: (fd: s32, bytes: *u8, count: u32) -> s32 #foreign libc "_write";
main :: () {}
"#;

/// A child process that prints `said child`.
#[cfg(unix)]
const CHILD: &str = "run_command(\"/bin/echo\", \"said child\");";

#[cfg(windows)]
const CHILD: &str = "run_command(\"cmd.exe\", \"/c\", \"echo said child\");";

fn build(dir: &Path, libraries: Option<&Path>) -> Command {
    let mut command = Command::new(JAIC);

    command
        .args(["hello.jai", "-check"])
        .current_dir(dir)
        .env("JAIC_PROGRESS", "live")
        .env_remove("NO_COLOR")
        .env_remove("CI")
        .env_remove("JACKET_PROJECT");

    // Windows draws a live line only on a console known to understand it.
    #[cfg(windows)]
    command.env("TERM", "xterm-256color");

    if let Some(libraries) = libraries {
        command.env("JAIC_NATIVE_LIBS", libraries);
    }

    command
}

fn on_terminal(dir: &Path, body: &str) -> Run {
    std::fs::write(
        dir.join("hello.jai"),
        format!("{LIBC}#run {{\n{body}\n}}\n"),
    )
    .unwrap();
    let run = run_on_terminal(&mut build(dir, None), Size::new(30, 100), None);
    let text = String::from_utf8_lossy(&run.output);

    assert!(run.status.success(), "{text}");
    run
}

fn said(run: &Run) -> Vec<String> {
    screen(&run.output)
        .into_iter()
        .filter(|line| line.contains("said "))
        .collect()
}

/// A shared library whose function prints `said by the library` on both streams, built into
/// `dir`. `None` where it is not built (no C compiler for it; Windows).
#[cfg(unix)]
fn shared_library(dir: &Path) -> Option<std::path::PathBuf> {
    toolchain::clang()?;
    std::fs::write(
        dir.join("said.c"),
        "#include <stdio.h>\n\
         void library_says(void) { puts(\"said by the library\"); fprintf(stderr, \"said by the library on stderr\\n\"); }\n",
    )
    .unwrap();
    let _ = toolchain::build_shared_library(&dir.join("said.c"), dir, "said").unwrap();

    Some(dir.to_path_buf())
}

#[cfg(windows)]
fn shared_library(_dir: &Path) -> Option<std::path::PathBuf> {
    None
}

/// Output written every way a build program can write it: each line appears once, in order, and
/// alone on its line, with the live line drawn in between.
#[test]
fn every_way_of_writing_output_shows_each_line_once_in_order() {
    let dir = TempDir::new("terminal-output-every-way");
    let libraries = shared_library(&dir);
    let library = libraries.is_some();

    let (declare, call) = if library {
        (
            "said :: #library \"said\";\nlibrary_says :: () #foreign said;\n",
            "library_says();\nsleep_milliseconds(500);\n",
        )
    } else {
        ("", "")
    };

    std::fs::write(
        dir.join("hello.jai"),
        format!(
            "{LIBC}{declare}#run {{\n\
             sleep_milliseconds(500);\n\
             print(\"said print\\n\");\n\
             sleep_milliseconds(500);\n\
             printf(\"said printf %d\\n\", 7);\n\
             sleep_milliseconds(500);\n\
             write(1, \"said write\\n\", 11);\n\
             sleep_milliseconds(500);\n\
             write(2, \"said write on stderr\\n\", 21);\n\
             sleep_milliseconds(500);\n\
             system(\"echo said system\");\n\
             sleep_milliseconds(500);\n\
             {CHILD}\n\
             sleep_milliseconds(500);\n\
             {call}\
             print(\"said print on stderr\\n\", to_standard_error = true);\n\
             sleep_milliseconds(500);\n}}\n"
        ),
    )
    .unwrap();
    let run = run_on_terminal(
        &mut build(&dir, libraries.as_deref()),
        Size::new(30, 100),
        None,
    );
    let text = String::from_utf8_lossy(&run.output);
    let mut expected = vec![
        "said print",
        "said printf 7",
        "said write",
        "said write on stderr",
        "said system",
        "said child",
    ];

    if library {
        expected.extend(["said by the library", "said by the library on stderr"]);
    }

    expected.push("said print on stderr");
    assert!(run.status.success(), "{text}");
    assert_eq!(said(&run), expected, "{text:?}");
    assert!(text.contains(LIVE), "the live line was never up: {text:?}");
}

/// A program that reads files and sleeps prints nothing, so the live line stays up.
#[test]
fn a_program_that_only_reads_and_sleeps_keeps_the_live_line_up() {
    let dir = TempDir::new("terminal-output-quiet");

    std::fs::write(
        dir.join("hello.jai"),
        "#import \"Basic\";\n#import \"File\";\nmain :: () {}\n\
         #run { for 1..12 { sleep_milliseconds(100); read_entire_file(\"hello.jai\"); } }\n",
    )
    .unwrap();
    let run = run_on_terminal(&mut build(&dir, None), Size::new(30, 100), None);
    let text = String::from_utf8_lossy(&run.output);

    assert!(run.status.success(), "{text}");
    assert!(text.matches(LIVE).count() >= 8, "{text:?}");
}

/// A child that asks `isatty` finds a terminal, so it colours its output; the colour reaches
/// the real terminal untouched.
#[cfg(unix)]
#[test]
fn a_child_that_tests_isatty_keeps_its_colours() {
    let dir = TempDir::new("terminal-output-colours");
    let run = on_terminal(
        &dir,
        r#"sleep_milliseconds(300);
system("if [ -t 1 ] && [ -t 2 ]; then printf '\\033[31msaid red\\033[0m\\n'; else echo said plain; fi");"#,
    );
    let text = String::from_utf8_lossy(&run.output);

    assert!(text.contains("\x1b[31msaid red\x1b[0m"), "{text:?}");
    assert_eq!(said(&run), ["said red"], "{text:?}");
}

/// The size of the real terminal reaches the program, and its changes follow.
#[cfg(unix)]
#[test]
fn the_window_size_reaches_the_program_and_follows_a_resize() {
    let dir = TempDir::new("terminal-output-size");

    std::fs::write(
        dir.join("hello.jai"),
        format!(
            "{LIBC}#run {{\n\
             sleep_milliseconds(300);\n\
             system(\"echo said $(stty size <&2)\");\n\
             sleep_milliseconds(3500);\n\
             system(\"echo said $(stty size <&2)\");\n}}\n"
        ),
    )
    .unwrap();
    let run = run_on_terminal(
        &mut build(&dir, None),
        Size::new(30, 100),
        Some((Duration::from_millis(2500), Size::new(40, 120))),
    );
    let text = String::from_utf8_lossy(&run.output);

    assert!(run.status.success(), "{text}");
    assert_eq!(said(&run), ["said 30 100", "said 40 120"], "{text:?}");
}

/// With standard output sent to a file, only standard error is on the terminal: the file gets
/// exactly what the program wrote.
#[cfg(unix)]
#[test]
fn output_sent_to_a_file_stays_out_of_the_terminal() {
    let dir = TempDir::new("terminal-output-file");
    let out = dir.join("out.txt");

    std::fs::write(
        dir.join("hello.jai"),
        format!(
            "{LIBC}#run {{\n\
             sleep_milliseconds(300);\n\
             print(\"said print\\n\");\n\
             write(1, \"said write\\n\", 11);\n\
             system(\"echo said system\");\n\
             print(\"said on stderr\\n\", to_standard_error = true);\n}}\n"
        ),
    )
    .unwrap();
    let file = std::fs::File::create(&out).unwrap();
    let run = run_with_stdout(
        &mut build(&dir, None),
        Size::new(30, 100),
        None,
        Some(Stdio::from(file)),
    );
    let text = String::from_utf8_lossy(&run.output);

    assert!(run.status.success(), "{text}");
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "said print\nsaid write\nsaid system\n"
    );
    assert_eq!(said(&run), ["said on stderr"], "{text:?}");
}

/// Output that stops inside a line does not get the status line drawn over it, and the next
/// row starts on a line of its own.
#[test]
fn a_line_left_open_is_finished_before_the_verdict() {
    let dir = TempDir::new("terminal-output-open");
    let run = on_terminal(
        &dir,
        "sleep_milliseconds(300);\nprint(\"said open\");\nsleep_milliseconds(700);",
    );
    let text = String::from_utf8_lossy(&run.output);

    assert_eq!(said(&run), ["said open"], "{text:?}");
}
