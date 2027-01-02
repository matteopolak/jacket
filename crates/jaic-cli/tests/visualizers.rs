//! Debugger visualizers (`docs/targets/debugger-visualizers.md`): each test builds
//! `tests/compiler/native/visualizers/main.jai` at `-O0`, stops a real debugger at the line
//! marked `// stop here` with the visualizers in `editors/debugger/` loaded, prints every local
//! of `main` and compares the text with a golden file beside the fixture. Every backend must give
//! the same text.
//!
//! A test skips, with an install note, when its debugger is missing or cannot run a program;
//! with `JACKET_TEST_REQUIRE_DEBUGGERS` set it fails instead. `INSTA_UPDATE=always` rewrites
//! the golden files.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use test_support::{TempDir, snapshot, toolchain};

/// How long a debugger gets for one session. Without permission to debug, lldb can wait forever.
const LIMIT: Duration = Duration::from_secs(240);

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    repo().join("tests/compiler/native/visualizers")
}

fn script(name: &str) -> PathBuf {
    let path = repo().join("editors/debugger").join(name);

    path.canonicalize()
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The stop line and the names of `main`'s locals declared before it, in order.
struct Fixture {
    line: usize,
    locals: Vec<String>,
}

fn fixture() -> Fixture {
    let source = std::fs::read_to_string(fixture_dir().join("main.jai")).unwrap();
    let lines: Vec<&str> = source.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.starts_with("main :: ()"))
        .expect("the fixture has `main`");
    let stop = lines
        .iter()
        .position(|l| l.trim_end().ends_with("// stop here"))
        .expect("the fixture marks its stop line");
    let locals = lines[start + 1..stop]
        .iter()
        .filter_map(|line| {
            let line = line.trim();
            let name: String = line
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let rest = line[name.len()..].trim_start();

            (!name.is_empty() && rest.starts_with(':')).then_some(name)
        })
        .collect();

    Fixture {
        line: stop + 1,
        locals,
    }
}

/// The backends each debugger test builds with: all write DWARF, and `CodeView` on Windows.
fn backends() -> Vec<&'static str> {
    let mut backends = vec!["llvm"];

    // `direct` compiles x86-64 and arm64 for Linux, macOS and Windows; the debugger tests of this
    // file run on a host that can run what it builds.
    if matches!(
        jaic::target::Target::host().cpu,
        jaic::target::TargetCpu::X64 | jaic::target::TargetCpu::Arm64
    ) {
        backends.push("direct");
    }

    backends
}

/// Build the fixture with `backend` into `dir`; returns the executable.
fn build(dir: &Path, backend: &str) -> PathBuf {
    let exe = dir.join(if cfg!(windows) {
        "prog.exe"
    } else {
        "prog"
    });
    let out = test_support::jaic!()
        .arg("main.jai")
        .arg("-exe")
        .arg(&exe)
        .args(["-O0", "-backend", backend])
        // The `codegen` row checked below shows only when progress is on.
        .env("JAIC_PROGRESS", "plain")
        .env("JAIC_STDLIB", repo().join("stdlib"))
        .current_dir(fixture_dir())
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "build with {backend} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // A build that went to the other backend would test that backend's debug information.
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        test_support::status::backend(&stderr).is_some_and(|b| b.starts_with(backend)),
        "{backend} did not write the build:\n{stderr}"
    );
    exe
}

/// `text` with addresses replaced by `0x…` and trailing spaces and carriage returns removed.
fn normalize(text: &str) -> String {
    let mut out = String::new();

    for line in text.lines() {
        let mut rest = line.trim_end();

        while let Some(at) = rest.find("0x") {
            let digits = rest[at + 2..]
                .bytes()
                .take_while(u8::is_ascii_hexdigit)
                .count();

            out.push_str(&rest[..at + 2]);

            if digits >= 5 {
                out.push('…');
            } else {
                out.push_str(&rest[at + 2..at + 2 + digits]);
            }

            rest = &rest[at + 2 + digits..];
        }

        out.push_str(rest);
        out.push('\n');
    }

    out
}

/// Compare `actual` with the golden file `name` beside the fixture.
fn check_golden(name: &str, backend: &str, actual: &str) {
    let path = fixture_dir().join(name);

    if snapshot::updating() && backend == "llvm" {
        std::fs::write(&path, actual).unwrap();
        return;
    }

    let expected = std::fs::read_to_string(&path).unwrap_or_default();

    if expected == actual {
        return;
    }

    let mut diff = String::new();

    for (i, (want, got)) in expected
        .lines()
        .chain(std::iter::repeat(""))
        .zip(actual.lines().chain(std::iter::repeat("")))
        .take(expected.lines().count().max(actual.lines().count()))
        .enumerate()
    {
        if want != got {
            let _ = writeln!(diff, "line {}:\n  - {want}\n  + {got}", i + 1);
        }
    }

    panic!(
        "{} differs for the {backend} build (rerun with INSTA_UPDATE=always to accept):\n{diff}\nfull output:\n{actual}",
        path.display()
    );
}

/// The lines of `text` from the first that starts with `from`.
fn from_line<'a>(text: &'a str, from: &str) -> &'a str {
    text.find(&format!("\n{from}"))
        .map_or(text, |at| &text[at + 1..])
}

/// Skip, or fail when debuggers are required, because `why`.
fn unusable(debugger: &str, why: &str) {
    assert!(
        !toolchain::debuggers_required(),
        "{debugger} cannot be used here: {why}"
    );
    toolchain::skip(&format!("{debugger} cannot be used here: {why}"));
}

fn run(command: &mut Command, debugger: &str) -> Option<String> {
    let Some(out) = test_support::process::output_within(command, LIMIT) else {
        unusable(
            debugger,
            &format!("the session did not finish in {LIMIT:?}"),
        );
        return None;
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();

    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Some(text)
}

#[test]
#[cfg(target_os = "linux")]
fn gdb_pretty_printers() {
    let Some(gdb) = toolchain::debugger("gdb") else {
        return;
    };
    let fixture = fixture();
    let dir = TempDir::new("visualizers-gdb");

    for backend in backends() {
        let exe = build(&dir, backend);
        let mut command = Command::new(&gdb);

        command
            .args(["-nx", "-batch", "-ex", "set debuginfod enabled off"])
            .args(["-ex", "set print pretty off", "-ex", "set width 0"])
            .arg("-ex")
            .arg(format!("source {}", script("jai_gdb.py").display()))
            .args([
                "-ex",
                &format!("break main.jai:{}", fixture.line),
                "-ex",
                "run",
            ])
            .args(["-ex", "echo == locals\\n"]);

        for local in &fixture.locals {
            command.args([
                "-ex",
                &format!("echo {local} \\n"),
                "-ex",
                &format!("print {local}"),
            ]);
        }

        command
            .args(["-ex", "echo == children\\n", "-ex", "print view.data[1]"])
            .args(["-ex", "print *info_point", "-ex", "print/r empty_text"])
            .args([
                "-ex",
                "disable pretty-printer global jai;string",
                "-ex",
                "print empty_text",
            ])
            .args(["-ex", "enable pretty-printer global jai;string"])
            .args(["-ex", "jai-check-layouts"])
            .arg(&exe);

        let Some(text) = run(&mut command, "gdb") else {
            return;
        };

        if !text.contains("== locals") {
            unusable(
                "gdb",
                &format!("it did not stop at the breakpoint:\n{text}"),
            );
            return;
        }

        // `$N = value` after each name, on one line.
        let shown = from_line(&text, "== locals")
            .lines()
            // GDB's own notes (and the blank line after a warning) vary with the backend.
            .filter(|l| !l.is_empty() && !l.starts_with("[Inferior") && !l.starts_with("warning:"))
            .map(|l| match l.find(" = ") {
                Some(at) if l.starts_with('$') => format!("= {}\n", &l[at + 3..]),
                _ => format!("{l}\n"),
            })
            .collect::<String>()
            .replace(" \n= ", " = ");

        check_golden("gdb.txt", backend, &normalize(&shown));
    }
}

#[test]
#[cfg(windows)]
fn cdb_natvis() {
    let Some(cdb) = toolchain::debugger("cdb") else {
        return;
    };
    let fixture = fixture();
    let dir = TempDir::new("visualizers-cdb");
    let natvis = script("jai.natvis");

    for backend in backends() {
        let exe = build(&dir, backend);

        // `.nvload` the checked-in file, then the same commands with only what jaic embedded in
        // the PDB: both must give the golden text.
        for load in [Some(&natvis), None] {
            let mut commands = Vec::new();

            if let Some(path) = load {
                commands.push(format!(".nvload {}", path.display()));
            }

            commands.push(format!("bp `main.jai:{}`", fixture.line));
            commands.push("g".to_string());
            commands.push(".echo == locals".to_string());

            for local in &fixture.locals {
                commands.push(format!("dx -r0 {local}"));
            }

            commands.push(".echo == children".to_string());

            for local in [
                "view",
                "names",
                "points",
                "table",
                "ids",
                "builder",
                "any_point",
            ] {
                commands.push(format!("dx -r1 {local}"));
            }

            commands.push("q".to_string());

            let mut command = Command::new(&cdb);

            command
                .arg("-lines")
                .arg("-c")
                .arg(commands.join("; "))
                .arg(&exe)
                .current_dir(&dir);

            let Some(text) = run(&mut command, "cdb") else {
                return;
            };

            if !text.contains("== locals") {
                unusable(
                    "cdb",
                    &format!("it did not stop at the breakpoint:\n{text}"),
                );
                return;
            }

            let shown: String = from_line(&text, "== locals")
                .lines()
                .take_while(|l| !l.contains("> q") && !l.starts_with("quit:"))
                .map(|l| format!("{l}\n"))
                .collect();
            let label = if load.is_some() {
                backend
            } else {
                "embedded"
            };

            check_golden("cdb.txt", label, &normalize(&shown));
        }
    }
}

/// The checks that run LLDB.
#[cfg(not(windows))]
mod lldb {
    use super::*;

    /// `text` with the members of the hidden `context` left out: they are the program's `Context`,
    /// which these formatters do not describe (crates/jaic-cli/tests/debug_info/context.rs reads them).
    fn fold_context(text: &str) -> String {
        let mut out = String::new();
        let mut folding = false;

        for line in text.lines() {
            if folding {
                folding = line != "}";

                continue;
            }

            folding = line == "(Context) context = {";
            out.push_str(if folding {
                "(Context) context = {...}"
            } else {
                line
            });
            out.push('\n');
        }

        out
    }

    /// `text` without the note lldb adds on macOS when its own look at the system's Objective-C classes
    /// runs out of time, which says nothing about the program or the formatters.
    fn without_objective_c_note(text: &str) -> String {
        const NOTE: &str = "\nwarning: could not execute support code to read Objective-C class data \
                            in the process. This may reduce the quality of type information \
                            available.\n";

        match text.split_once(NOTE) {
            Some((before, after)) => format!("{before}\n{}", after.trim_start_matches('\n')),
            None => text.to_string(),
        }
    }

    #[test]
    fn the_objective_c_note_is_left_out_and_other_warnings_stay() {
        let note = "warning: could not execute support code to read Objective-C class data in the \
                    process. This may reduce the quality of type information available.";

        assert_eq!(
            without_objective_c_note(&format!("shown\n{note}\n\n")),
            "shown\n"
        );
        assert_eq!(
            without_objective_c_note(&format!("shown\n{note}\n\nerror: x\n")),
            "shown\nerror: x\n"
        );
        assert_eq!(
            without_objective_c_note("shown\nwarning: no debug information\n"),
            "shown\nwarning: no debug information\n"
        );
    }

    #[test]
    fn lldb_formatters() {
        let Some(lldb) = toolchain::debugger("lldb") else {
            return;
        };
        let fixture = fixture();
        let dir = TempDir::new("visualizers-lldb");

        for backend in backends() {
            let exe = build(&dir, backend);
            let mut command = Command::new(&lldb);

            // User startup files are not test inputs.
            command
                .args(["--no-lldbinit", "--batch"])
                .arg("-o")
                .arg(format!(
                    "command script import {}",
                    script("jai_lldb.py").display()
                ))
                .args(["-o", &format!("b main.jai:{}", fixture.line), "-o", "run"])
                .args(["-o", "frame variable"])
                .args([
                    "-o",
                    "frame variable view[1] names[1] points[0].x *info_point",
                ])
                .args([
                    "-o",
                    "type category disable jai",
                    "-o",
                    "frame variable text",
                ])
                .args(["-o", "type category enable jai", "-o", "jai-check-layouts"])
                .arg(&exe);

            let Some(text) = run(&mut command, "lldb") else {
                return;
            };

            if text.contains("error: process launch failed") || !text.contains("stop reason") {
                unusable(
                    "lldb",
                    &format!("it did not stop at the breakpoint:\n{text}"),
                );
                return;
            }

            let shown = fold_context(&normalize(&without_objective_c_note(from_line(
                &text,
                "(lldb) frame variable",
            ))));

            for local in &fixture.locals {
                assert!(
                    shown.contains(&format!(") {local} = ")),
                    "`frame variable` does not show `{local}`:\n{shown}"
                );
            }

            check_golden("lldb.txt", backend, &shown);
        }
    }

    /// lldb takes a one-byte integer for a character, so without a format a pixel reads `'\x87'`.
    #[test]
    fn lldb_shows_one_byte_integers_as_numbers() {
        let Some(lldb) = toolchain::debugger("lldb") else {
            return;
        };
        let dir = TempDir::new("visualizers-lldb-bytes");
        let source = "#import \"Basic\";\n\
                      main :: () {\n\
                      u: u8 = 135;\n\
                      s: s8 = -5;\n\
                      print(\"% %\\n\", u, s); // stop\n\
                      }\n";

        std::fs::write(dir.join("bytes.jai"), source).unwrap();
        let out = test_support::jaic!()
            .args(["bytes.jai", "-exe", "prog", "-O0"])
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .current_dir(dir.path())
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut command = Command::new(&lldb);

        command
            .current_dir(dir.path())
            .args(["--batch", "--no-lldbinit", "-o"])
            .arg(format!(
                "command script import {}",
                script("jai_lldb.py").display()
            ))
            .args([
                "-o",
                "breakpoint set --file bytes.jai --line 5",
                "-o",
                "run",
            ])
            .args(["-o", "frame variable u s", "prog"]);

        let Some(text) = run(&mut command, "lldb") else {
            return;
        };

        if !text.contains("stop reason") {
            unusable(
                "lldb",
                &format!("it did not stop at the breakpoint:\n{text}"),
            );
            return;
        }

        assert!(text.contains("u = 135\n"), "{text}");
        assert!(text.contains("s = -5\n"), "{text}");
    }
}
