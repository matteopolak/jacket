//! Ours: however a run of jaic ends, its output is complete, its exit code is the one the outcome
//! calls for, and its temporary files are gone. The process exits without tearing the compile
//! down, so nothing may be left for that to do.
use std::path::Path;
use std::process::Output;

use test_support::TempDir;

/// Compile-time output well past what a pipe holds, which ends without a line break.
const PRINTS: &str = r#"
#import "Basic";
#run {
    for 1..20000 print("line % of the compile-time output, to fill a pipe\n", it);
    print("the end");
}
main :: () {}
"#;

const EXITS: &str = r#"
#import "Basic";
main :: () { print("from the %", "program"); exit(7); }
"#;

const WRONG: &str = r#"main :: () { x: int = "no"; }"#;

/// A build program that compiles `file` in a workspace of its own.
fn builds(file: &str) -> String {
    format!(
        r#"
#import "Basic";
#import "Compiler";
#run {{
    w := compiler_create_workspace("built");
    options := get_build_options(w);
    options.output_executable_name = "built";
    set_build_options(options, w);
    add_build_file("{file}", w);
    print("queued");
}}
main :: () {{}}
"#
    )
}

/// Runs jaic in `dir` with a folder for temporary files that must be empty afterwards.
fn run(dir: &Path, args: &[&str]) -> Output {
    let temporary = dir.join("temporary");

    std::fs::create_dir_all(&temporary).unwrap();
    let output = test_support::jaic!()
        .arg("-no_color")
        .args(args)
        .current_dir(dir)
        .env("TMPDIR", &temporary)
        .env("TMP", &temporary)
        .env("TEMP", &temporary)
        .output()
        .expect("jaic runs");
    let left: Vec<_> = std::fs::read_dir(&temporary)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();

    assert!(left.is_empty(), "{args:?} left {left:?}");
    output
}

#[test]
fn every_way_a_run_ends_keeps_its_output_and_its_exit_code() {
    let dir = TempDir::new("exit-paths");

    for (name, text) in [
        ("prints.jai", PRINTS),
        ("exits.jai", EXITS),
        ("wrong.jai", WRONG),
        ("build.jai", &builds("exits.jai")),
        ("build-wrong.jai", &builds("wrong.jai")),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }

    // The arguments, the exit code, the end of the standard output, and whether there is an error.
    let cases: [(&[&str], i32, &str, bool); 9] = [
        (&["prints.jai", "-check"], 0, "the end", false),
        (&["exits.jai", "-exe", "plain"], 0, "", false),
        (&["exits.jai", "-interp"], 7, "from the program", false),
        (&["wrong.jai", "-check"], 1, "", true),
        (&["wrong.jai", "-exe", "wrong"], 1, "", true),
        (&["build.jai", "-exe", "script"], 0, "queued", false),
        (&["build-wrong.jai", "-exe", "script"], 1, "queued", true),
        (&["missing.jai"], 1, "", true),
        (&["-no_such_option"], 2, "", true),
    ];

    for (args, code, end, error) in cases {
        let output = run(&dir, args);
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(code), "{args:?}: {err}");
        assert!(out.ends_with(end), "{args:?}: {err}");
        assert_eq!(err.contains("error"), error, "{args:?}: {err}");
    }

    let output = run(&dir, &["prints.jai", "-check"]);

    assert_eq!(
        String::from_utf8_lossy(&output.stdout).lines().count(),
        20_001
    );
}

#[test]
fn output_to_a_file_is_complete() {
    let dir = TempDir::new("exit-output-file");
    let out = dir.join("out.txt");

    std::fs::write(dir.join("prints.jai"), PRINTS).unwrap();
    let status = test_support::jaic!()
        .args(["prints.jai", "-check"])
        .current_dir(&*dir)
        .stdout(std::fs::File::create(&out).unwrap())
        .status()
        .unwrap();
    let text = std::fs::read_to_string(&out).unwrap();

    assert!(status.success());
    assert_eq!(text.lines().count(), 20_001);
    assert!(text.ends_with("the end"));
}

/// The bytes of every file below `dir`.
fn bytes_below(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();

            if entry.file_type().unwrap().is_dir() {
                bytes_below(&entry.path())
            } else {
                entry.metadata().unwrap().len()
            }
        })
        .sum()
}

#[test]
fn what_a_build_put_in_its_cache_serves_the_next() {
    let dir = TempDir::new("exit-cache");
    let build = ["exits.jai", "-exe", "cached", "-cache", "cache"];

    std::fs::write(dir.join("exits.jai"), EXITS).unwrap();
    assert!(run(&dir, &build).status.success());
    let first = bytes_below(&dir.join("cache"));

    assert!(run(&dir, &build).status.success());
    let added = bytes_below(&dir.join("cache")) - first;

    // The second build keeps a few more library modules, and compiles nothing again.
    assert!(added * 10 < first, "{first} bytes, then {added} more");
}

/// The child has none of the compiler's other threads, so it would wait for them for good.
#[cfg(unix)]
#[test]
fn a_child_that_compile_time_code_forks_ends_with_the_run() {
    let dir = TempDir::new("forked-child");

    for (name, fork) in [
        ("fork", "fork()"),
        ("forkpty", "forkpty(*terminal, null, null, null)"),
    ] {
        let file = format!("{name}.jai");

        std::fs::write(
            dir.join(&file),
            format!(
                r#"
#import "Basic";
#import "POSIX";

ends :: () -> bool {{
    terminal: s32;
    child := {fork};
    if child == 0 return false;
    status: s32;
    for 1..1000 {{
        if waitpid(child, *status, WNOHANG) == child return true;
        usleep(10_000);
    }}
    kill(child, SIGKILL);
    waitpid(child, *status, 0);
    return false;
}}

#assert #run ends() "the child of {name} went on compiling";
main :: () {{}}
"#
            ),
        )
        .unwrap();
        let output = run(&dir, &[&file, "-check"]);

        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// Only the thread that forks exists in the child: handing a turn to one of the parent's others
/// would leave it waiting for good.
#[cfg(unix)]
#[test]
fn a_forked_child_runs_without_the_other_threads() {
    let dir = TempDir::new("forked-threads");

    std::fs::write(
        dir.join("threads.jai"),
        r#"
#import "Basic";
#import "POSIX";
#import "Thread";

stop := false;

count :: (thread: *Thread) -> s64 {
    total := 0;
    while !stop total += 1;
    return total;
}

main :: () {
    threads: [4] Thread;
    for *threads { thread_init(it, count); thread_start(it); }

    ended := 0;
    for 1..8 {
        child := fork();
        if child == 0 {
            total := 0;
            for 1..300_000 total += it;
            usleep(1000);
            _exit(ifx total == 45_000_150_000 then cast(s32) 7 else 8);
        }

        status: s32;
        for 1..500 {
            if waitpid(child, *status, WNOHANG) == child {
                if status == 7 << 8 ended += 1;
                child = 0;
                break;
            }
            usleep(10_000);
        }
        if child {
            kill(child, SIGKILL);
            waitpid(child, *status, 0);
            break;
        }
    }

    stop = true;
    for *threads { thread_is_done(it, -1); thread_deinit(it); }
    print("% of 8 children ended", ended);
}
"#,
    )
    .unwrap();
    let output = run(&dir, &["threads.jai", "-interp"]);

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "8 of 8 children ended",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
