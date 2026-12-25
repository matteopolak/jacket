//! `--fix` must leave a program that compiles and does what it did, or leave the code alone.
use std::path::Path;

use jailint::config::{Config, Level};
use jailint::{Lint, RULES};
use test_support::TempDir;

/// `source` with `rule`'s machine-applicable fixes applied. Both versions must compile.
fn fixed(rule: &str, source: &str) -> String {
    let dir = TempDir::new("jailint-fix-safety");
    let file = dir.join("main.jai");
    let lint = |text: &str| {
        std::fs::write(&file, text).unwrap();
        let mut config = Config {
            root: dir.path().to_path_buf(),
            ..Config::default()
        };

        let others = jaic::meaning::rules::RULES.iter().map(|r| r.name);

        for name in RULES.iter().map(|r| r.name).chain(others) {
            config.levels.rules.insert(name.to_string(), Level::Allow);
        }

        config
            .levels
            .rules
            .insert(jailint::config::COMPILER.to_string(), Level::Allow);
        config.levels.rules.insert(rule.to_string(), Level::Warn);
        let report = jailint::driver::run(&jailint::driver::Options {
            compiler_options: jaic::sema::Options::host(),
            source: None,
            paths: vec![file.clone()],
            import_dirs: Vec::new(),
            stdlib: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
            config,
            jobs: 1,
            verbose: false,
            add_sources: Vec::new(),
            limits: jaic::ide::lint_compile::CheckLimits::new(
                jaic::ide::lint_compile::CheckLimits::DEFAULT_EVAL_STEPS,
                0.0,
            ),
            library: false,
            overlay: std::collections::BTreeMap::new(),
        });

        assert!(
            report.incomplete.is_empty(),
            "does not compile: {:?}\n{text}",
            report.incomplete
        );
        report.lints
    };
    let mut text = source.to_string();

    // A fix around another waits for the next pass.
    loop {
        let lints = lint(&text);
        let refs: Vec<&Lint> = lints.iter().collect();
        let (out, applied) = jailint::fix::apply(&text, &refs);

        if applied == 0 {
            return out;
        }

        text = out;
    }
}

/// `rule` must not change `source`.
fn kept(rule: &str, source: &str) {
    assert_eq!(fixed(rule, source), source);
}

#[test]
fn every_cast_spelling_is_removed_whole() {
    let before = "\
#import \"Basic\";

main :: () {
    x: s32 = 5;
    a := cast(s32) x;
    b := x.(s32);
    c := cast(s32, x);
    d := cast(s32, (x));
    y: s64 = 6;
    e := cast(s32, cast(s32) y);
    print(\"% % % % %\\n\", a, b, c, d, e);
}
";
    let after = "\
#import \"Basic\";

main :: () {
    x: s32 = 5;
    a := x;
    b := x;
    c := x;
    d := (x);
    y: s64 = 6;
    e := (cast(s32) y);
    print(\"% % % % %\\n\", a, b, c, d, e);
}
";

    assert_eq!(fixed("redundant_cast", before), after);
}

/// A loop over `hp` by index, `body` being the rest of the loop body.
fn counting(body: &str) -> String {
    format!(
        "#import \"Basic\";
#import \"Sort\";

Mark :: struct {{ at: int; }}
operator + :: (a: Mark, b: int) -> Mark {{ hp[0] = b; return a; }}

hp: [..] int;

hit :: (i: int) {{ hp[i] -= 1; }}
hit_through :: (p: *[..] int, i: int) {{ p.*[i] -= 1; }}
spawn :: () {{ array_add(*hp, 1); }}

main :: () {{
    array_add(*hp, 3);
    other: [..] int;
    indirect := hit;
    view: [] int = hp;
    for i: 0..hp.count - 1 {{
        {body}
        print(\"%\\n\", hp[i]);
    }}
}}
"
    )
}

#[test]
fn a_loop_whose_calls_reach_the_array_keeps_its_index() {
    for body in [
        "hit(i);",
        "hit_through(*hp, i);",
        "spawn();",
        "array_add(*hp, 2);",
        "indirect(i);",
        "p := *hp[0]; p.* = 1;",
        // A view of the same elements, handed to the library.
        "quick_sort(view, x => x);",
        // An operator of the program's own.
        "m: Mark; m += i;",
    ] {
        kept("index_only_loop", &counting(body));
    }

    // Calls that cannot reach it leave the fix in place.
    let out = fixed("index_only_loop", &counting("array_add(*other, i);"));

    assert!(out.contains("for hp {"), "{out}");
}

#[test]
fn loops_over_indices_keep_labels_and_inserted_code() {
    let program = |body: &str| {
        format!(
            "#import \"Basic\";

main :: () {{
    xs: [3] int;
    for i: 0..xs.count - 1 {{
        {body}
        print(\"%\\n\", xs[i]);
    }}
}}
"
        )
    };

    for body in [
        "if xs[i] == 1 break i;",
        "if xs[i] == 1 continue i;",
        "#insert \"a := i;\";",
    ] {
        kept("index_only_loop", &program(body));
    }
}

/// A counter `n` next to a loop over `names`, with `body` inside it.
fn counted(body: &str) -> String {
    format!(
        "#import \"Basic\";

show :: (names: [] string, grid: [] [] int) {{
    n := 0;

    for names {{
        {body}
        n += 1;
    }}
}}

main :: () {{
    show(.[\"a\"], .[.[1]]);
}}
"
    )
}

#[test]
fn a_counter_is_only_replaced_where_it_index_means_the_same() {
    for body in [
        "defer print(\"%\\n\", n);",
        "defer { print(\"%\\n\", n); }",
        "for grid[n] print(\"%\\n\", it);",
        "#insert \"a := n;\";",
        "for grid[0] print(\"% %\\n\", it, n);",
        "{ it_index := 7; print(\"% %\\n\", it_index, n); }",
    ] {
        kept("manual_index_counter", &counted(body));
    }

    // A named index shadowed by an inner loop or a declaration.
    for body in [
        "for i: 0..1 print(\"% %\\n\", i, n);",
        "{ i := 9; print(\"% %\\n\", i, n); }",
    ] {
        kept(
            "manual_index_counter",
            &counted(body).replace("for names {", "for name, i: names {"),
        );
    }

    // A shadowing `n` is another variable: it stays.
    let out = fixed(
        "manual_index_counter",
        &counted("print(\"%\\n\", n);\n        { n := 9; print(\"%\\n\", n); }"),
    );

    assert!(out.contains("print(\"%\\n\", it_index);"), "{out}");
    assert!(out.contains("{ n := 9; print(\"%\\n\", n); }"), "{out}");
}

#[test]
fn fixes_do_not_drop_comments() {
    let program = |statement: &str| {
        format!(
            "#import \"Basic\";

main :: () {{
    x: s32 = 5;
    flag := true;
    {statement}
    print(\"% %\\n\", x, flag);
}}
"
        )
    };

    for (rule, statement) in [
        ("manual_assign_op", "x = x + /* why */ 2;"),
        ("manual_assign_op", "x = x /* why */ + 2;"),
        ("identity_op", "x = x + /* why */ 0;"),
        ("identity_op", "y := x + /* why */ 0; x = y;"),
        ("bool_comparison", "if flag == /* why */ true x = 1;"),
        ("redundant_cast", "y := cast(s32) /* why */ x; x = y;"),
        ("redundant_cast", "y := cast(s32, x /* why */); x = y;"),
        (
            "index_only_loop",
            "s := \"ab\"; for i: 0../* why */s.count - 1 print(\"%\", s[i]);",
        ),
    ] {
        kept(rule, &program(statement));
    }

    // A comment the replacement keeps does not hold the fix back.
    let out = fixed("manual_assign_op", &program("x = x + (2 /* why */ + 1);"));

    assert!(
        out.contains("x += 2 /* why */ + 1;") || out.contains("x += (2 /* why */ + 1);"),
        "{out}"
    );
}

#[test]
fn an_unused_result_keeps_its_place() {
    let program = |names: &str| {
        format!(
            "#import \"Basic\";

parse :: () -> int, bool #must {{ return 1, true; }}

main :: () {{
    {names} := parse();
    print(\"%\\n\", v);
}}
"
        )
    };

    assert_eq!(fixed("unused_variable", &program("v, ok")), program("v, _"));
}

#[test]
fn declarations_that_run_code_at_compile_time_stay() {
    for declaration in [
        "GENERATED :: #run write_tables();",
        "GENERATED :: write_tables();",
        "generated := #run write_tables();",
        "Table :: struct { size :: #run write_tables(); }",
    ] {
        kept(
            "unused_private_declaration",
            &format!(
                "#import \"Basic\";

write_tables :: () -> int {{ return 1; }}

main :: () {{
    print(\"%\\n\", write_tables());
}}

#scope_file

{declaration}
"
            ),
        );
    }
}

#[test]
fn removing_a_rule_comment_leaves_the_code_around_it() {
    let program = |body: &str| format!("#import \"Basic\";\n\nmain :: () {{\n{body}}}\n");

    for (before, after) in [
        (
            "    x := 1 /* ==== */;\n    print(\"%\", x);\n",
            "    x := 1;\n    print(\"%\", x);\n",
        ),
        (
            "    x := 1; /* ==== */\n    print(\"%\", x);\n",
            "    x := 1;\n    print(\"%\", x);\n",
        ),
        (
            "    x := /* ==== */ 1;\n    print(\"%\", x);\n",
            "    x := 1;\n    print(\"%\", x);\n",
        ),
        (
            "    /* ==== */ x := 1;\n    print(\"%\", x);\n",
            "    x := 1;\n    print(\"%\", x);\n",
        ),
        (
            "    defer/*====*/print(\"a\");\n",
            "    defer print(\"a\");\n",
        ),
    ] {
        assert_eq!(fixed("banner_comment", &program(before)), program(after));
    }

    // The notes of a declaration are not the comment's.
    let noted = "Thing :: struct {\n    value: int; // ----\n    @Hidden\n}\n\nmain :: () {\n    thing: Thing;\n}\n";

    assert_eq!(
        fixed("banner_comment", noted),
        noted.replace(" // ----", "")
    );
}

#[test]
fn a_loop_over_pointers_reaches_the_members_behind_each() {
    let program = |body: &str| {
        format!(
            "#import \"Basic\";

Thing :: struct {{
    value: int;
}}

show :: (things: [] *Thing) {{
    for i: 0..things.count - 1 {{
        {body}
    }}
}}

main :: () {{
    one: Thing;
    show(.[*one]);
}}
"
        )
    };

    // A write behind the pointer changes no element, and could change the array.
    kept("index_only_loop", &program("things[i].value += 1;"));

    let out = fixed(
        "index_only_loop",
        &program("print(\"%\", things[i].value);"),
    );

    assert!(out.contains("for things {"), "{out}");

    // Here the loop visits pointers to the elements.
    let out = fixed(
        "index_only_loop",
        &program("print(\"%\", things[i].value); things[i] = null;"),
    );

    assert!(out.contains("it.*.value"), "{out}");
}

/// The second guard: whatever rule offers it, no fix over any case of any rule may leave a
/// program that stops compiling. (The first, checking again after `--fix`, is not built.)
#[test]
fn every_fix_over_every_case_leaves_a_program_that_compiles() {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/lint");
    let mut folders = vec![cases];
    let mut files = Vec::new();

    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();

            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "jai") {
                files.push(path);
            }
        }
    }

    files.sort();
    let mut applied = 0;
    let broken: Vec<String> = files
        .iter()
        .filter_map(|f| broken_by_fixes(f, &mut applied))
        .collect();

    assert!(broken.is_empty(), "{}", broken.join("\n"));
    // The cases hold a fix for most rules that have one: far fewer means none were tried.
    assert!(applied > 50, "only {applied} fixes applied");
}

/// `file` with every rule's fixes applied beside its neighbours, when it compiled before and
/// no longer does.
fn broken_by_fixes(file: &Path, total: &mut usize) -> Option<String> {
    let dir = TempDir::new("jailint-every-fix");
    let folder = file.parent().unwrap();

    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();

        if path.is_file() {
            std::fs::copy(&path, dir.join(path.file_name().unwrap().to_str().unwrap())).unwrap();
        }
    }

    let copy = dir.join(file.file_name().unwrap().to_str().unwrap());
    let run = || {
        let mut config = Config {
            root: dir.path().to_path_buf(),
            ..Config::default()
        };
        let others = jaic::meaning::rules::RULES.iter().map(|r| r.name);

        for name in RULES.iter().map(|r| r.name).chain(others) {
            config.levels.rules.insert(name.to_string(), Level::Warn);
        }

        jailint::driver::run(&jailint::driver::Options {
            compiler_options: jaic::sema::Options::host(),
            source: None,
            paths: vec![copy.clone()],
            import_dirs: Vec::new(),
            stdlib: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
            config,
            jobs: 1,
            verbose: false,
            add_sources: Vec::new(),
            limits: jaic::ide::lint_compile::CheckLimits::new(
                jaic::ide::lint_compile::CheckLimits::DEFAULT_EVAL_STEPS,
                0.0,
            ),
            library: false,
            overlay: std::collections::BTreeMap::new(),
        })
    };
    let mut report = run();

    if !report.incomplete.is_empty() {
        return None;
    }

    let mut applied_rules = Vec::new();

    // A fix around another waits for the next pass; one that undoes another would never end.
    for _ in 0..8 {
        let text = std::fs::read_to_string(&copy).unwrap();
        let lints: Vec<&Lint> = report
            .lints
            .iter()
            .filter(|l| Path::new(&l.path).file_name() == copy.file_name())
            .collect();
        let (out, applied) = jailint::fix::apply(&text, &lints);

        if applied == 0 {
            return None;
        }

        *total += applied;
        applied_rules.extend(jailint::fix::choose(&lints).iter().map(|l| l.rule));
        std::fs::write(&copy, &out).unwrap();
        report = run();

        if !report.incomplete.is_empty() {
            return Some(format!(
                "{}: after {applied_rules:?}: {:?}",
                file.display(),
                report.incomplete
            ));
        }
    }

    None
}
