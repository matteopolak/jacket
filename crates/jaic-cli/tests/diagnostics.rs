//! What `jaic` tells the user when something goes wrong: runtime check failures with their
//! call stack, compile errors with suggestions, and command-line mistakes.
//! The message style is described in `crates/jaic-syntax/src/diagnostics.rs`.
use test_support::TempDir;
#[path = "diagnostics/commands.rs"]
mod commands;
#[path = "diagnostics/library_bindings.rs"]
mod library_bindings;
#[path = "diagnostics/resolution.rs"]
mod resolution;
#[path = "diagnostics/runtime_failures.rs"]
mod runtime_failures;

use std::path::Path;
use std::process::Output;

/// Write `source` as `dir/name` and run `jaic` on it with the mode option `mode` (`-check`,
/// `-interp`, or empty for a build) and `args`.
fn jaic_on(dir: &Path, name: &str, source: &str, mode: &str, args: &[&str]) -> Output {
    let path = dir.join(name);

    std::fs::write(&path, source).unwrap();
    let mut command = vec![path.to_str().unwrap()];

    command.extend(Some(mode).filter(|m| !m.is_empty()));
    jaic(dir, &command, args)
}

fn jaic(dir: &Path, command: &[&str], args: &[&str]) -> Output {
    test_support::jaic!()
        .args(command)
        .args(args)
        .current_dir(dir)
        // The plain layout, whatever the terminal running the tests.
        .env_remove("FORCE_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("JAIC_DIAGNOSTICS")
        .env_remove("JACKET_DRIVER")
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Each needle appears in `text`, in order.
#[track_caller]
fn assert_in_order(text: &str, needles: &[&str]) {
    let mut rest = text;

    for needle in needles {
        match rest.find(needle) {
            Some(at) => rest = &rest[at + needle.len()..],
            None => panic!("expected {needle:?} (in this order) in:\n{text}"),
        }
    }
}

/// A literal format string should use as many arguments as the call passes (a warning, as in
/// Jai: compilation goes on); `\%` is a plain
/// percent sign, `%N` selects an argument, and a format that is not a literal is not checked.
#[test]
fn format_string_argument_count_is_checked() {
    let dir = TempDir::new("format-count");
    let check = |name: &str, body: &str| {
        let source = format!("#import \"Basic\";\nmain :: () {{\n    n := 1;\n{body}\n}}\n");
        jaic_on(&dir, name, &source, "-check", &[])
    };

    let few = check("few.jai", "    print(\"% is %\\n\", n);");

    assert_eq!(few.status.code(), Some(0), "{}", stderr(&few));
    assert_in_order(
        &stderr(&few),
        &[
            "few.jai:4:5: warning[format-missing-argument]: incorrect number of arguments supplied to `print`: the format string requires 2 arguments, but 1 argument is given",
            "help: pass a value for every `%`",
        ],
    );

    let many = check("many.jai", "    s := tprint(\"done\\n\", n, 2);");

    assert_eq!(many.status.code(), Some(0), "{}", stderr(&many));
    assert_in_order(
        &stderr(&many),
        &[
            "many.jai:4:10: warning[format-extra-argument]: incorrect number of arguments supplied to `tprint`: the format string requires 0 arguments, but 2 arguments are given",
            "help: add a `%` for each argument",
        ],
    );

    let fine = check(
        "fine.jai",
        "    print(\"100\\% of %1 and %1: %\\n\", n, n);\n    format := \"%\";\n    print(format);\n    print(\"%00\\n\");\n    print(\"%%\\n\", n, n);",
    );

    assert_eq!(fine.status.code(), Some(0), "{}", stderr(&fine));
}

#[test]
fn statements_after_a_return_get_a_warning() {
    let dir = TempDir::new("after-return-warning");
    let source = "\
f :: (x: int) -> int {
    if x > 0 { return 1; x += 1; }
    for 1..3 { continue; x += 1; }
    return 2;
    Constant :: 5;
}
main :: () {
    f(1);
}
";
    let output = jaic_on(&dir, "t.jai", source, "-check", &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    let text = stderr(&output);

    assert_in_order(
        &text,
        &[
            "t.jai:2:26: warning[unreachable_statements]: statements in block after `return` are never reached",
            "t.jai:3:26: warning[unreachable_statements]: statements in block after `continue` are never reached",
        ],
    );
    assert_eq!(text.matches("never reached").count(), 2, "{text}");
}

#[test]
fn a_float_literal_that_float32_changes_gets_a_warning() {
    let dir = TempDir::new("float32-rounding-warning");
    let source = "\
main :: () {
    a := 12342345234.0;
    b: float = 16777217.0;
    c: float = 0.000000001;
    d := 0.1;
    e: float = 1.0 / 3.0;
    f: float64 = 16777217.0;
    g: float = 200000.125;
}
";
    let output = jaic_on(&dir, "t.jai", source, "-check", &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    let text = stderr(&output);

    assert_in_order(
        &text,
        &[
            "t.jai:2:10: warning[convert-literal-float32]: this literal is 12342345728 as a float32",
            "t.jai:3:16: warning[convert-literal-float32]: this literal is 16777216 as a float32",
        ],
    );
    assert_eq!(text.matches("as a float32").count(), 2, "{text}");
}

#[test]
fn a_float32_literal_warning_offers_the_float32_spelling() {
    let dir = TempDir::new("float32-rounding-fix");
    let source = "\
main :: () {
    a: float = 31415.92653;
    b: float = 16777217.0;
}
";
    let output = jaic_on(&dir, "t.jai", source, "-check", &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    let text = stderr(&output);

    assert_in_order(
        &text,
        &[
            "help: write `31415.926`, the float32 the program gets",
            "help: write `16777216.0`, the float32 the program gets",
        ],
    );
}

#[test]
fn a_body_that_can_fall_off_its_end_gets_a_warning() {
    let dir = TempDir::new("missing-return-warning");
    let source = "\
E :: enum { A; B; }
open :: (x: int) -> int {
    if x > 0 return 1;
}
all_enum :: (e: E) -> int {
    if #complete e == { case .A; return 1; case .B; return 2; }
}
with_default :: (x: int) -> int {
    if x == { case 1; return 1; case; return 2; }
}
forever :: () -> int {
    while true { if open(1) == 2 return 1; }
}
named :: () -> (r: int) { }
chosen :: () -> int {
    #if true { return 1; } else { }
}
through_middle :: (x: int) -> int {
    if x == { case 1; #through; case; return 2; }
}
through_last :: (x: int) -> int {
    if x == { case 1; return 1; case; #through; }
}
main :: () {
    open(1); all_enum(.A); with_default(1); forever(); named(); chosen();
    through_middle(1); through_last(1);
}
";
    let output = jaic_on(&dir, "t.jai", source, "-check", &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    let text = stderr(&output);

    // `open`, `forever` (a loop whose body does not always return) and `through_last` (its last
    // case has no next one to go on to) warn; the other switches, the chosen `#if` branch and
    // `named` (it returns its results at the end) do not.
    for at in ["t.jai:2:", "t.jai:11:", "t.jai:21:"] {
        assert_in_order(
            &text,
            &[
                at,
                "warning[proc-not-all-control]: not all control paths return a value",
            ],
        );
    }

    assert_eq!(text.matches("not all control paths").count(), 3, "{text}");
}

#[test]
fn a_switch_on_a_constant_checks_every_case() {
    let dir = TempDir::new("const-switch");
    let source = "#import \"Basic\";\nMode :: enum { A; B; }\nM :: Mode.A;\nmain :: () {\n    if #complete M == {\n        case .A; print(\"a\\n\");\n        case .B; x: int = \"not an int\"; print(\"%\\n\", x);\n    }\n}\n";
    let output = jaic_on(&dir, "const_switch.jai", source, "-check", &[]);

    assert!(!output.status.success(), "{}", stderr(&output));
    assert_in_order(&stderr(&output), &["const_switch.jai:7:27", "int"]);
    // The cases that do not match count for `#complete` too.
    let source = "Mode :: enum { A; B; }\nM :: Mode.A;\nmain :: () {\n    if #complete M == {\n        case .A;\n    }\n}\n";
    let output = jaic_on(&dir, "const_complete.jai", source, "-check", &[]);

    assert!(!output.status.success(), "{}", stderr(&output));
    assert_in_order(&stderr(&output), &["has no case for .B"]);
}

#[test]
fn a_failed_initializer_reports_its_own_error_and_nothing_after_it() {
    let dir = TempDir::new("failed_initializer");
    let source = "#import \"Basic\";\nhelper :: () {\n    owner := Nope.make();\n    size := owner.count + 1;\n    print(\"%\\n\", size);\n}\nmain :: () { helper(); }\n";
    let output = jaic_on(&dir, "main.jai", source, "-check", &[]);

    assert!(!output.status.success());
    let text = stderr(&output);

    assert_eq!(text.matches("error[").count(), 1, "{text}");
    assert!(text.contains("unknown identifier `Nope`"), "{text}");
    assert!(
        !text.contains("`owner`") && !text.contains("`size`"),
        "{text}"
    );
}

/// A build file that reports a declaration of a file it added to another workspace points the
/// error at that declaration, though the build file's own compile never loaded the file.
#[test]
fn report_on_a_file_of_another_workspace_points_at_it() {
    let dir = TempDir::new("report-other-workspace");
    let build = r#"#import "Basic";
#import "Compiler";
#run build();
build :: () {
    w := compiler_create_workspace("checked");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("checked.jai", w);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;
            for typechecked.declarations {
                if it.expression.name == "deep" {
                    compiler_report("too many levels of pointer indirection", make_location(it.expression));
                }
            }
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
    set_build_options_dc(.{do_output = false});
}
"#;

    std::fs::write(
        dir.join("checked.jai"),
        "deep: ***int; // three levels\nmain :: () {}\n",
    )
    .unwrap();
    let output = jaic_on(&dir, "build.jai", build, "-check", &[]);
    let text = stderr(&output);

    assert!(!output.status.success(), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| {
            l.contains("error[metaprogram-report]: too many levels of pointer indirection")
        })
        .unwrap_or_else(|| panic!("{text}"));

    assert!(lines[at].contains("checked.jai:1:1"), "{text}");
    assert_eq!(
        lines[at + 1].trim(),
        "deep: ***int; // three levels",
        "{text}"
    );
    // The underline stops before the comment.
    assert_eq!(
        lines[at + 2].trim(),
        "^".repeat("deep: ***int".len()),
        "{text}"
    );
    assert!(text.contains("reported by the metaprogram here"), "{text}");
    assert!(!text.contains("reported for "), "{text}");
}

/// A metaprogram's report at a byte inside a string literal (a word of SQL, say) underlines
/// that word, not the rest of the line.
#[test]
fn report_inside_a_string_underlines_the_word() {
    let dir = TempDir::new("report-in-string");
    // The line the report points at, and the carets under it.
    let report = |name: &str, text: &str, line: u32, column: u32| {
        let source = dir.join(name);
        let program = format!(
            "#import \"Compiler\";\n{text}\n#run compiler_report(\"no such column\", .{{ fully_pathed_filename = #file, line_number = {line}, character_number = {column} }});\n"
        );

        std::fs::write(&source, program).unwrap();
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

        assert!(!output.status.success(), "{stderr}");
        let lines: Vec<&str> = stderr.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.contains("error[metaprogram-report]: no such column"))
            .unwrap_or_else(|| panic!("{stderr}"));

        (
            lines[at + 1].trim().to_string(),
            lines[at + 2].trim().to_string(),
            stderr,
        )
    };
    let (line, carets, stderr) = report("one.jai", "SQL :: \"select id, emal from users\";", 2, 20);

    assert_eq!(
        (line.as_str(), carets.as_str()),
        ("SQL :: \"select id, emal from users\";", "^^^^"),
        "{stderr}"
    );
    let (line, carets, stderr) = report(
        "here.jai",
        "TEXT :: #string DONE\nselect id\nfrom users where emial = 1\nDONE",
        4,
        18,
    );

    assert_eq!(
        (line.as_str(), carets.as_str()),
        ("from users where emial = 1", "^^^^^"),
        "{stderr}"
    );
}

/// A report that names no place is an error on the `#run` that started the code, and the call
/// that made it is a note.
#[test]
fn an_unlocated_report_is_an_error_on_the_run() {
    let dir = TempDir::new("report-on-run");
    let source = dir.join("run.jai");

    std::fs::write(
        &source,
        "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"something is wrong\");\n}\n#run,stallable build();\nmain :: () {}\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .arg("-check")
        .arg(&source)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let lines: Vec<&str> = stderr.lines().collect();
    let at = lines
        .iter()
        .position(|l| {
            l.contains("run.jai:5:1: error[metaprogram-report]: compile-time code reported an error: something is wrong")
        })
        .unwrap_or_else(|| panic!("{stderr}"));

    assert_eq!(lines[at + 1].trim(), "#run,stallable build();", "{stderr}");
    assert!(
        stderr.contains("run.jai:3:5: note: reported by the metaprogram here"),
        "{stderr}"
    );
    assert!(!stderr.contains("started here"), "{stderr}");
}

#[test]
fn a_rejected_construct_in_the_program_file_is_an_error_with_a_fix() {
    let dir = TempDir::new("rejected-construct");
    let output = jaic_on(
        &dir,
        "main.jai",
        "#library,link_always \"libm\";\nmain :: () { }\n",
        "-check",
        &[],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_in_order(
        &stderr(&output),
        &[
            "error[unnamed-library-directive]: `#library` needs a name here",
            "help: bind it to a name: `lib :: #library,link_always \"name\";`",
        ],
    );
}

#[test]
fn a_rejected_construct_in_an_imported_module_is_an_error_too() {
    let dir = TempDir::new("rejected-construct-module");

    std::fs::create_dir_all(dir.join("Lib")).unwrap();
    std::fs::write(
        dir.join("Lib/module.jai"),
        "#library,link_always \"libm\";\ngo :: () { }\n",
    )
    .unwrap();
    let output = jaic_on(
        &dir,
        "main.jai",
        "#import \"Lib\";\nmain :: () { go(); }\n",
        "-check",
        &["-I", dir.to_str().unwrap()],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("error[unnamed-library-directive]"),
        "{}",
        stderr(&output)
    );
}

/// Started by `jacket` (`JACKET_DRIVER`), `jaic` suggests the `jacket` commands a user can type.
#[test]
fn started_by_jacket_it_suggests_jacket_commands() {
    let dir = TempDir::new("driver");
    let run = |args: &[&str]| {
        let output = test_support::jaic!()
            .args(args)
            .current_dir(&dir)
            .env("JAIC_DIAGNOSTICS", "plain")
            .env("JACKET_DRIVER", "jacket")
            .output()
            .unwrap();

        stderr(&output)
    };

    std::fs::write(dir.join("ok.jai"), "main :: () {}\n").unwrap();
    assert_in_order(
        &run(&["ok.jai", "--", "a"]),
        &[
            "error[cli-usage]: `--` hands arguments to the program, which only `jacket run` runs",
            "help: use `jacket run -- ...`",
            "help: arguments for the metaprogram go after a lone `-`, as in `jacket build - release`",
        ],
    );
    assert_in_order(
        &run(&["ok.jai", "-interp", "extra"]),
        &["help: arguments for the program go after `--`: `jacket run -- extra`"],
    );
    assert_in_order(
        &run(&[]),
        &[
            "help: usage: jacket build [options] [file.jai] [options]",
            "help: `jacket build -help` lists the options",
        ],
    );
}

/// A file named by its absolute path is shown relative to the working directory in help lines.
#[test]
fn help_lines_show_files_relative_to_the_working_directory() {
    let dir = TempDir::new("relative-help");
    let file = dir.join("ok.jai");

    std::fs::write(&file, "x :: 1;\n").unwrap();
    let path = file.to_str().unwrap();

    for (args, expected) in [
        (vec![path, "-exe", "out"], "or use `jaic ok.jai -check`"),
        (
            vec![path, "--", "a"],
            "help: use `jaic ok.jai -interp -- ...`",
        ),
        (
            vec![path, "-interp", "extra"],
            "`jaic ok.jai -interp -- extra`",
        ),
    ] {
        let text = stderr(&jaic(&dir, &args, &[]));

        assert!(text.contains(expected), "{args:?}: {text}");
    }
}
