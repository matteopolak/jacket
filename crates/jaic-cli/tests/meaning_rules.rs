//! The rules `jaic` owns because they read what the checker recorded: each `tests/lint/<rule>`
//! fixture run through `jaic -check` reports the findings its snapshot lists.
use std::path::{Path, PathBuf};

use test_support::TempDir;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The `line:column` of every `--> file:line:col` in a rendering that is for `rule`.
fn places(text: &str, rule: &str) -> Vec<String> {
    let header = format!("warning[{rule}]");
    let mut out = Vec::new();
    let mut lines = text.lines();

    while let Some(line) = lines.next() {
        if line.starts_with(&header)
            && let Some(at) = lines.next().and_then(|l| l.trim().strip_prefix("--> "))
        {
            let mut parts = at.rsplitn(3, ':');
            let (col, line) = (parts.next().unwrap(), parts.next().unwrap());

            out.push(format!("{line}:{col}"));
        }
    }

    out
}

fn run(file: &Path, args: &[&str]) -> String {
    let output = test_support::jaic!()
        .arg(file)
        .arg("-check")
        .arg("-no_color")
        .args(args)
        .env("JAIC_STDLIB", repo().join("stdlib"))
        .output()
        .unwrap();

    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn fixture(rule: &str, case: &str) -> PathBuf {
    repo().join("tests/lint").join(rule).join(case)
}

fn check_rule(rule: &str) {
    check_rule_with(rule, &[]);
}

/// `check_rule` for a rule that is off unless asked for, with `base` the flags that ask.
fn check_rule_with(rule: &str, base: &[&str]) {
    let expected = places(
        &std::fs::read_to_string(fixture(rule, "bad.snap")).unwrap(),
        rule,
    );

    assert!(!expected.is_empty(), "{rule}: the snapshot lists nothing");
    let text = run(&fixture(rule, "bad.jai"), base);

    assert_eq!(places(&text, rule), expected, "{rule}:\n{text}");
    let text = run(&fixture(rule, "good.jai"), base);

    assert!(
        places(&text, rule).is_empty(),
        "{rule} reports its good case:\n{text}"
    );
    let text = run(&fixture(rule, "bad.jai"), &[base, &["-A", rule]].concat());

    assert!(
        places(&text, rule).is_empty(),
        "-A {rule} still reports:\n{text}"
    );
    let text = run(&fixture(rule, "bad.jai"), &[base, &["-D", rule]].concat());

    assert!(
        text.contains(&format!("error[{rule}]")),
        "-D {rule} does not deny:\n{text}"
    );
}

#[test]
fn unused_variable_reports_its_fixture() {
    check_rule("unused_variable");
}

#[test]
fn unused_parameter_reports_its_fixture() {
    check_rule("unused_parameter");
}

#[test]
fn unused_private_declaration_reports_its_fixture() {
    check_rule("unused_private_declaration");
}

#[test]
fn unused_import_reports_its_fixture() {
    check_rule("unused_import");
}

/// A program that does not compile left code unchecked, so what it never used is not known.
#[test]
fn a_program_with_an_error_reports_no_unused_import() {
    let dir = std::env::temp_dir().join(format!("jaic-meaning-error-{}", std::process::id()));
    let file = dir.join("main.jai");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &file,
        "#import \"Math\";\nmain :: () { x: int = \"not a number\"; }\n",
    )
    .unwrap();
    let text = run(&file, &[]);

    std::fs::remove_dir_all(&dir).ok();
    assert!(text.contains("error["), "the program fails:\n{text}");
    assert!(
        places(&text, "unused_import").is_empty(),
        "an unused import is reported in a program that did not compile:\n{text}"
    );
}

#[test]
fn unused_note_reports_its_fixture() {
    check_rule_with("unused_note", &["-W", "unused_note"]);
}

#[test]
fn unreachable_declaration_reports_its_fixture() {
    check_rule_with(
        "unreachable_declaration",
        &["-W", "unreachable_declaration"],
    );
}

#[test]
fn unused_result_reports_its_fixture() {
    check_rule("unused_result");
}

#[test]
fn unknown_allow_reports_its_fixture() {
    check_rule("unknown_allow");
}

/// `jaic` judges the names of the rules it owns only: the fixture's other stale names
/// (`todo_marker`, `float_equality`) belong to rules that only `jailint` runs, so nothing here
/// shows whether they are used. `jailint` reports all of them from the same fixture.
#[test]
fn unused_suppression_judges_the_rules_jaic_owns() {
    let bad = fixture("unused_suppression", "bad.jai");
    let text = run(&bad, &[]);

    assert_eq!(places(&text, "unused_suppression"), ["19:3"], "{text}");
    let text = run(&fixture("unused_suppression", "good.jai"), &[]);

    assert!(
        places(&text, "unused_suppression").is_empty(),
        "reports its good case:\n{text}"
    );
    let text = run(&bad, &["-A", "unused_suppression"]);

    assert!(places(&text, "unused_suppression").is_empty(), "{text}");
    let text = run(&bad, &["-D", "unused_suppression"]);

    assert!(text.contains("error[unused_suppression]"), "{text}");
}

/// A rule `jacket.toml` allows reports nothing, and one it raises to `deny` fails the build,
/// with no flag naming either.
#[test]
fn a_rule_set_only_in_the_project_file_takes_that_level() {
    let dir = test_support::TempDir::new("lint-levels");

    std::fs::write(dir.join("main.jai"), "main :: () {\n    spare := 4;\n}\n").unwrap();
    std::fs::write(
        dir.join("jacket.toml"),
        "[lint.rules]\nunused_variable = \"allow\"\n",
    )
    .unwrap();
    let text = run(&dir.join("main.jai"), &[]);

    assert!(places(&text, "unused_variable").is_empty(), "{text}");
    std::fs::write(
        dir.join("jacket.toml"),
        "[lint.rules]\nunused_variable = \"deny\"\n",
    )
    .unwrap();
    let text = run(&dir.join("main.jai"), &[]);

    assert!(text.contains("error[unused_variable]"), "{text}");
}

/// The rules that read the editor's record and the ones that read the marks can run together.
#[test]
fn unused_result_reports_beside_unreachable_declaration() {
    let text = run(
        &fixture("unused_result", "bad.jai"),
        &["-W", "unreachable_declaration"],
    );

    assert!(!places(&text, "unused_result").is_empty(), "{text}");
}

/// A program with an unused parameter in `f`, `others` written beside it, and `head` before the procedure.
fn unused_parameter_beside(head: &str, others: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir()
        .join(format!(
            "jaic-variants-{}-{}",
            std::process::id(),
            head.len()
        ))
        .join("program");

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.jai"),
        format!("{head}\nf :: (a: int, b: int) -> int {{ return a; }}\nmain :: () {{ x := f(1, 2); if x == 9 return; }}\n"),
    )
    .unwrap();

    for (name, text) in others {
        std::fs::write(dir.join(name), text).unwrap();
    }

    run(&dir.join("main.jai"), &["-W", "unused_parameter"])
}

/// A file beside the program that nothing names is not read for variants, however large it is and
/// whatever it defines: the parameter is reported.
#[test]
fn an_unrelated_file_beside_the_program_is_not_a_variant() {
    let mut big = String::from("f :: (a: int, b: int) -> int { return b; }\n");

    for i in 0..20_000 {
        big.push_str(&format!("g{i} :: (x: int) -> int {{ return x; }}\n"));
    }

    let text = unused_parameter_beside("", &[("other.jai", &big)]);

    assert_eq!(places(&text, "unused_parameter").len(), 1, "{text}");
}

/// A file the program names in a branch the build does not select is a variant.
#[test]
fn a_file_named_in_a_dead_branch_is_a_variant() {
    let other = "f :: (a: int, b: int) -> int { return b; }\n";
    let text = unused_parameter_beside(
        "#if false {\n    #load \"other.jai\";\n}\n",
        &[("other.jai", other)],
    );

    assert!(places(&text, "unused_parameter").is_empty(), "{text}");
}

/// The lints read the tokens and comments the compile made: asking for them lexes nothing more,
/// whether the files were lexed on the parse workers or by the compile itself. The loaded file
/// has a `#load` of its own and every rule that reads tokens has something to say.
#[test]
fn lints_do_not_lex_a_file_again() {
    let dir = TempDir::new("lints-lex-once");
    let main = dir.join("main.jai");

    std::fs::write(
        &main,
        "#import \"Math\";\n#load \"part.jai\";\n\nmain :: () {\n    part(1);\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("part.jai"),
        "#load \"leaf.jai\";\n\n// jailint: allow(unused_result)\npart :: (spare: int) {\n    unused := 1;\n    leaf();\n}\n",
    )
    .unwrap();
    std::fs::write(dir.join("leaf.jai"), "leaf :: () {\n}\n").unwrap();

    let lexed = |args: &[&str]| {
        let text = run(&main, &[args, &["-timings_raw"]].concat());
        let count: u64 = text
            .lines()
            .find_map(|l| l.strip_prefix("jaic-stat: lexed-bytes "))
            .unwrap_or_else(|| panic!("no lexed-bytes line:\n{text}"))
            .parse()
            .unwrap();

        (count, text)
    };

    for parse in [&[][..], &["-serial_parse"]] {
        let (without, _) = lexed(&[parse, &["-A", "warnings"]].concat());
        let (with, text) = lexed(parse);

        for rule in ["unused_import", "unused_variable", "unused_parameter"] {
            assert!(
                !places(&text, rule).is_empty(),
                "no {rule} finding:\n{text}"
            );
        }

        assert_eq!(with, without, "{parse:?}:\n{text}");
    }
}

/// Saying how to remove an unused variable walks the file no further than finding the parameter
/// next to it: with no `#run`, `#code` or `#insert` there is no operand to look for, and a
/// statement after a `{` or a `;` is no unbraced body.
#[test]
fn an_unused_variable_costs_no_walk_of_its_file() {
    let dir = TempDir::new("lints-walk-once");
    let main = dir.join("main.jai");

    std::fs::write(
        &main,
        "f :: (spare: int) {\n    unused := 1;\n    other := 2;\n}\n\nmain :: () {\n    f(1);\n}\n",
    )
    .unwrap();

    let visited = |args: &[&str]| {
        let text = run(&main, &[args, &["-timings_raw"]].concat());

        text.lines()
            .find_map(|l| l.strip_prefix("jaic-stat: tree-nodes-visited "))
            .unwrap_or_else(|| panic!("no tree-nodes-visited line:\n{text}"))
            .parse::<u64>()
            .unwrap()
    };

    assert_eq!(visited(&[]), visited(&["-A", "unused_variable"]));
}

#[test]
fn a_warning_in_a_file_with_no_suppression_reads_it_no_second_time() {
    let dir = TempDir::new("jaic-meaning-no-suppression");
    let file = dir.join("main.jai");
    // With the default lints off the compile keeps no tokens, so a table needs a second read.
    let off: Vec<String> = [
        "unused_variable",
        "unused_parameter",
        "unused_private_declaration",
        "unused_import",
        "unused_note",
        "unreachable_declaration",
        "unused_result",
        "unknown_allow",
        "unused_suppression",
    ]
    .iter()
    .flat_map(|rule| ["-A".to_string(), (*rule).to_string()])
    .collect();
    let mut args = vec!["-check", "-timings_raw"];

    args.extend(off.iter().map(String::as_str));

    let lexed = |text: &str| {
        std::fs::write(&file, text).unwrap();

        let out = run(&file, &args);

        out.lines()
            .find_map(|line| line.strip_prefix("jaic-stat: lexed-bytes "))
            .unwrap_or_else(|| panic!("no count in {out}"))
            .parse::<usize>()
            .unwrap()
    };
    // The same length, with and without a warning.
    let program =
        "f :: (a: s32) -> s64 { return cast(s64) a << 3; }\nmain :: () { f(1); }\n".to_string();
    let quiet = program.replace("<<", "+ ");

    assert_eq!(lexed(&program), lexed(&quiet));
}
