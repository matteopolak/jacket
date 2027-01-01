//! Each rule against its cases in `tests/lint/<rule>/`:
//!
//! - `bad.jai` must produce exactly the diagnostics in the snapshot `bad.snap` (rendered
//!   without color), with only that rule enabled.
//! - `bad.fixed.jai`, when present, is `bad.jai` with the machine-applicable fixes applied.
//!   It stays a Jai file because `fixed_cases_are_clean` lints it again.
//! - `good.jai` must produce nothing for that rule.
//! - `example.jai` is the short, realistic case the rule's documentation page shows: exactly one
//!   finding of that rule, snapshotted as `example.snap` (which the page embeds). The optional
//!   `example-fixed.jai` is the same code fixed, and must produce nothing. An `example.toml`
//!   (a `jacket.toml`) sets what the example needs, such as a lower `max-complexity`; the page
//!   shows it.
//!
//! `tests/lint/suppressed/` holds code every rule would fire on, silenced in source: it must
//! produce nothing with every rule enabled.
//!
//! Run with `INSTA_UPDATE=always` to rewrite the snapshots and `bad.fixed.jai` files from the
//! current output.
use std::path::{Path, PathBuf};

use jailint::config::{Config, Level};
use jailint::render::{Style, render};
use jailint::{Lint, RULES};
use test_support::TempDir;

fn repo() -> PathBuf {
    // Spelled as the compiler spells paths: std's `canonicalize` adds `\\?\` on Windows.
    jaic::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("the repository root exists")
}

/// Lint `file` with `levels` on top of every rule allowed.
fn lint(file: &Path, levels: &[(&str, Level)]) -> (Vec<Lint>, String) {
    lint_with(
        file,
        levels,
        Config {
            // The cases are checked whatever their notes: `magic_number` skips `@test` bodies by default.
            magic_number_in_tests: Some(true),
            ..Config::default()
        },
    )
}

/// [`lint`] with other settings in `config`.
fn lint_with(file: &Path, levels: &[(&str, Level)], config: Config) -> (Vec<Lint>, String) {
    let mut options = jaic::sema::Options::host();

    // `unportable_asm`'s cases are x86-64 programs: only there do their blocks compile.
    if levels.iter().any(|&(rule, _)| rule == "unportable_asm") {
        jaic::target::select_os_cpu(&mut options, None, Some(jaic::target::TargetCpu::X64));
    }

    lint_target(file, levels, config, options)
}

fn lint_target(
    file: &Path,
    levels: &[(&str, Level)],
    config: Config,
    compiler_options: jaic::sema::Options,
) -> (Vec<Lint>, String) {
    let (lints, text, incomplete) = lint_outcome(file, levels, config, compiler_options);

    assert!(
        incomplete.is_empty(),
        "{} must compile: {incomplete:?}",
        file.display()
    );
    (lints, text)
}

/// [`lint`] for a case that does not compile: the lints, and the files that did not check.
fn lint_failing(file: &Path, levels: &[(&str, Level)]) -> (Vec<Lint>, String) {
    let (lints, text, incomplete) =
        lint_outcome(file, levels, Config::default(), jaic::sema::Options::host());

    assert!(
        !incomplete.is_empty(),
        "{} must not compile",
        file.display()
    );
    (lints, text)
}

fn lint_outcome(
    file: &Path,
    levels: &[(&str, Level)],
    mut config: Config,
    compiler_options: jaic::sema::Options,
) -> (Vec<Lint>, String, Vec<(PathBuf, String)>) {
    config.root = repo();
    // These rules compile for the other systems themselves. Their cases import Unix code, so the
    // program's own compile is for Linux on every host.
    let mut compiler_options = compiler_options;

    if levels
        .iter()
        .any(|(rule, _)| ["platform_leak", "unportable_run"].contains(rule))
    {
        compiler_options.os = jaic::target::TargetOs::Linux;
    }

    // `platform_leak`'s cases: their folder is held to every system, and POSIX is Unix only.
    config.portability = jailint::config::Portability {
        targets: Vec::new(),
        cpus: Vec::new(),
        portable: vec!["tests/lint/platform_leak/**".parse().unwrap()],
        platforms: vec![(
            "stdlib/POSIX/**".parse().unwrap(),
            jailint::config::Platforms {
                systems: vec![jaic::target::TargetOs::Linux, jaic::target::TargetOs::MacOS],
                cpus: Vec::new(),
            },
        )],
    };

    // Only the rules asked for: the others, and the compiler's warnings, stay out.
    for (name, _) in every_rule() {
        config.levels.rules.insert(name.to_string(), Level::Allow);
    }

    config
        .levels
        .rules
        .insert(jailint::config::COMPILER.to_string(), Level::Allow);

    for (rule, level) in levels {
        config.levels.rules.insert(rule.to_string(), *level);
    }

    let options = jailint::driver::Options {
        compiler_options,
        source: None,
        paths: vec![file.to_path_buf()],
        import_dirs: Vec::new(),
        stdlib: repo().join("stdlib"),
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
    };
    let outcome = jailint::driver::run(&options);
    let text = std::fs::read_to_string(file).expect("the case is readable");

    (outcome.lints, text, outcome.incomplete)
}

/// Every rule the linter runs: its own and the ones `jaic` owns, with their default levels.
fn every_rule() -> Vec<(&'static str, Level)> {
    RULES
        .iter()
        .map(|r| (r.name, r.default()))
        .chain(jaic::meaning::rules::RULES.iter().map(|r| {
            let info = jaic::lints::lint(r.name).expect("a meaning rule is registered");

            (r.name, info.default)
        }))
        .collect()
}

fn rendered(lints: &[Lint], text: &str, file: &Path) -> String {
    let shown = test_support::snapshot::slashed(file.strip_prefix(repo()).unwrap_or(file));
    let mut out = String::new();
    let lines = jaic::source::LineIndex::new(text);

    for l in lints {
        let default = every_rule()
            .into_iter()
            .find(|(name, _)| *name == l.rule)
            .map_or(Level::Warn, |(_, default)| default);

        out.push_str(&render(l, text, &lines, &shown, default, &Style::PLAIN));
        out.push('\n');
    }

    out
}

/// Compare `actual` with the Jai file at `path` (or rewrite it when updating snapshots).
fn expect_file(path: &Path, actual: &str) {
    test_support::snapshot::assert_generated_file(path, actual, "");
}

/// Rules a case needs on besides its own: a suppression is only unused when the rules it
/// names ran.
fn companions(rule: &str) -> &'static [&'static str] {
    match rule {
        "unused_suppression" => &[
            "unused_variable",
            "unused_parameter",
            "float_equality",
            "todo_marker",
        ],
        _ => &[],
    }
}

/// The levels for the case of `rule`: the rule at `level`, and its companions at `warn`.
fn case_levels(rule: &str, level: Level) -> Vec<(&str, Level)> {
    std::iter::once((rule, level))
        .chain(companions(rule).iter().map(|c| (*c, Level::Warn)))
        .collect()
}

#[test]
fn every_rule_has_cases() {
    let dir = repo().join("tests/lint");

    for (name, _) in every_rule() {
        assert!(
            dir.join(name).join("bad.jai").is_file()
                && dir.join(name).join("good.jai").is_file()
                && dir.join(name).join("example.jai").is_file(),
            "tests/lint/{name}/ needs bad.jai, good.jai and example.jai (the case its docs page shows)",
        );
    }
}

#[test]
fn every_rule_is_documented() {
    // Each rule has its own section, which becomes the page `jailint::rule_url` links findings
    // and editor diagnostics to (through the generated docs/reference/lint-rules.md).
    let doc = std::fs::read_to_string(repo().join("docs/tools/jailint.md"))
        .expect("docs/tools/jailint.md is readable");

    for (name, _) in every_rule() {
        let r = Named {
            name,
        };

        assert!(
            doc.contains(&format!("\n### {}\n", r.name)),
            "docs/tools/jailint.md needs a `### {}` section",
            r.name
        );
        assert!(
            r.name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "`{}`: the docs site keeps only lowercase letters, digits and `_` of a heading in its page path",
            r.name
        );
    }
}

/// How many tests share the rules' cases (each takes every `RULE_PARTS`-th rule), so they run side by side.
const RULE_PARTS: usize = 8;

struct Named {
    name: &'static str,
}

fn rules_match_their_cases(part: usize) {
    for (name, default) in every_rule().into_iter().skip(part).step_by(RULE_PARTS) {
        rule_matches_its_case(name, default);
    }
}

/// The rules `jaic` owns give the same findings, fixes and examples when `jailint` runs them.
#[test]
fn the_rules_jaic_owns_match_their_cases() {
    for r in jaic::meaning::rules::RULES {
        let info = jaic::lints::lint(r.name).expect("a meaning rule is registered");

        rule_matches_its_case(r.name, info.default);
    }
}

fn rule_matches_its_case(name: &'static str, default: Level) {
    let dir = repo().join("tests/lint");

    {
        let r = Named {
            name,
        };
        let level = match default {
            Level::Allow => Level::Warn,
            other => other,
        };
        let case = dir.join(r.name);
        let bad = case.join("bad.jai");
        let (lints, text) = lint(&bad, &case_levels(r.name, level));

        assert!(
            !lints.is_empty(),
            "{} finds nothing in its bad case",
            r.name
        );
        test_support::assert_snapshot_in!(&case, "bad", rendered(&lints, &text, &bad));
        let refs: Vec<&Lint> = lints.iter().collect();
        let (fixed, applied) = jailint::fix::apply(&text, &refs);
        let fixed_path = case.join("bad.fixed.jai");

        // The linter skips text that does not parse, so `fixed_cases_are_clean` would pass it.
        assert!(
            jaic::parser::parse_file(jaic::source::FileId(0), &fixed).is_ok(),
            "{}: the fixed bad case does not parse:\n{fixed}",
            r.name
        );

        if applied > 0 {
            expect_file(&fixed_path, &fixed);
        } else {
            assert!(!fixed_path.exists(), "{} has no fixes to apply", r.name);
        }

        let example = case.join("example.jai");
        let settings = case.join("example.toml");
        let (lints, text) = if settings.exists() {
            let mut config = Config::load(&settings).expect("example.toml is valid");

            config.magic_number_in_tests = Some(true);
            lint_with(&example, &case_levels(r.name, level), config)
        } else {
            lint(&example, &case_levels(r.name, level))
        };

        assert!(
            lints.len() == 1 && lints[0].rule == r.name,
            "{} example.jai must produce exactly one finding of the rule:\n{}",
            r.name,
            rendered(&lints, &text, &example)
        );
        test_support::assert_snapshot_in!(&case, "example", rendered(&lints, &text, &example));
        let example_fixed = case.join("example-fixed.jai");

        if example_fixed.exists() {
            let (lints, text) = if settings.exists() {
                let config = Config::load(&settings).expect("example.toml is valid");
                lint_with(&example_fixed, &case_levels(r.name, level), config)
            } else {
                lint(&example_fixed, &case_levels(r.name, level))
            };

            assert!(
                lints.is_empty(),
                "{} example-fixed.jai still produces findings:\n{}",
                r.name,
                rendered(&lints, &text, &example_fixed)
            );
        }

        let good = case.join("good.jai");
        let (lints, text) = lint(&good, &case_levels(r.name, level));

        assert!(
            lints.is_empty(),
            "{} fires on its good case:\n{}",
            r.name,
            rendered(&lints, &text, &good)
        );
    }
}

macro_rules! rule_case_parts {
    ($($name:ident: $part:expr),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                rules_match_their_cases($part);
            }
        )*
    };
}

rule_case_parts!(
    rules_match_their_cases_part_1: 0,
    rules_match_their_cases_part_2: 1,
    rules_match_their_cases_part_3: 2,
    rules_match_their_cases_part_4: 3,
    rules_match_their_cases_part_5: 4,
    rules_match_their_cases_part_6: 5,
    rules_match_their_cases_part_7: 6,
    rules_match_their_cases_part_8: 7,
);

#[test]
fn suppressions_silence_every_rule() {
    let file = repo().join("tests/lint/suppressed/main.jai");
    let levels: Vec<(&str, Level)> = every_rule()
        .into_iter()
        .map(|(name, _)| (name, Level::Warn))
        .collect();
    let (lints, text) = lint(&file, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn programs_may_print_and_exit() {
    // `print_in_module` and `exit_in_module` look only at files that belong to a module.
    let file = repo().join("tests/lint/module_scope/main.jai");
    let levels = [
        ("print_in_module", Level::Warn),
        ("exit_in_module", Level::Warn),
    ];
    let (lints, text) = lint(&file, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
    // So may the programs in a `tests` folder inside a module's directory.
    let file = repo().join("tests/lint/print_in_module/tests/program.jai");
    let (lints, text) = lint(&file, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn generated_files_are_skipped_by_unused_rules() {
    let file = repo().join("tests/lint/unused_import/generated.jai");
    let levels: Vec<(&str, Level)> = [
        "unused_import",
        "unused_parameter",
        "unused_variable",
        "unused_result",
    ]
    .into_iter()
    .map(|r| (r, Level::Warn))
    .collect();
    let (lints, text) = lint(&file, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn an_ignored_lock_result_is_reported() {
    let file = repo().join("tests/lint/unused_result/locks.jai");
    let (lints, text) = lint(&file, &[("unused_result", Level::Warn)]);
    let shown = rendered(&lints, &text, &file);

    assert_eq!(lints.len(), 1, "{shown}");
    assert!(
        shown.contains("the lock may not have been taken"),
        "{shown}"
    );
}

#[test]
fn private_declarations_in_files_with_insert_are_left_alone() {
    let file = repo().join("tests/lint/unused_private_declaration/insert.jai");
    let (lints, text) = lint(&file, &[("unused_private_declaration", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn privacy_is_what_the_compiler_decided_around_static_ifs() {
    let file = repo().join("tests/lint/unused_private_declaration/scope-in-if.jai");
    let (lints, text) = lint(&file, &[("unused_private_declaration", Level::Warn)]);
    let shown = rendered(&lints, &text, &file);

    assert!(shown.contains("`kept_private`"), "{shown}");
    assert!(!shown.contains("`visible_elsewhere`"), "{shown}");
}

#[test]
fn files_generated_with_a_tool_are_skipped_by_enum_member_prefix() {
    let file = repo().join("tests/lint/enum_member_prefix/generated.jai");
    let (lints, text) = lint(&file, &[("enum_member_prefix", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn generated_files_skip_style_and_pedantic_rules_only() {
    let file = repo().join("tests/lint/float_equality/generated.jai");
    let levels = [
        ("float_equality", Level::Warn),
        ("reversed_range", Level::Warn),
    ];
    let (lints, text) = lint(&file, &levels);
    let rules: Vec<&str> = lints.iter().map(|l| l.rule).collect();

    assert_eq!(
        rules,
        ["reversed_range"],
        "{}",
        rendered(&lints, &text, &file)
    );
}

#[test]
fn a_restriction_rule_runs_in_a_generated_file() {
    let file = repo().join("tests/lint/exit_in_module/generated.jai");
    let (lints, text) = lint(&file, &[("exit_in_module", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &file));
}

#[test]
fn rules_about_spelling_read_macro_bodies() {
    let file = repo().join("tests/lint/mixed_case_hex_literals/macro.jai");
    let levels = [
        ("assert_constant", Level::Warn),
        ("mixed_case_hex_literals", Level::Warn),
        ("unnecessary_semicolon", Level::Warn),
    ];
    let (lints, text) = lint(&file, &levels);
    let rules: Vec<&str> = lints.iter().map(|l| l.rule).collect();

    assert_eq!(
        rules,
        [
            "assert_constant",
            "mixed_case_hex_literals",
            "unnecessary_semicolon"
        ],
        "{}",
        rendered(&lints, &text, &file)
    );
}

#[test]
fn comments_a_generator_copied_from_a_header_hold_no_links() {
    let file = repo().join("tests/lint/broken_doc_link/generated.jai");
    let (lints, text) = lint(&file, &[("broken_doc_link", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &file));
}

#[test]
fn fixed_cases_are_clean() {
    // Applying the fixes must leave code the rule no longer fires on (and that compiles).
    let dir = repo().join("tests/lint");

    for (name, _) in every_rule() {
        let r = Named {
            name,
        };
        let fixed = dir.join(r.name).join("bad.fixed.jai");

        if !fixed.exists() {
            continue;
        }

        let (lints, text) = lint(&fixed, &case_levels(r.name, Level::Warn));

        // The linter skips a file that does not parse, so a broken fix would pass as clean.
        if let Err(error) = jaic::parser::parse_file(jaic::source::FileId(0), &text) {
            panic!("{} does not parse: {error:?}", fixed.display());
        }

        // What is left carries no fix to apply (a nested loop that keeps `index_only_loop`
        // from using `it`).
        let lints: Vec<Lint> = lints
            .into_iter()
            .filter(|l| l.fix.as_ref().is_some_and(|f| f.machine_applicable))
            .collect();

        assert!(
            lints.is_empty(),
            "{} still has fixes to apply after its fixes:\n{}",
            r.name,
            rendered(&lints, &text, &fixed)
        );
    }
}

#[test]
fn unused_parameter_variants_in_a_file_the_program_names() {
    // `platform/main.jai` loads `macos/window.jai` and names `windows/window.jai` in a branch the build does not
    // select: both define `set_title` with the same parameter names, so the ignored `title` is the other's.
    // `platform/linux/window.jai` is a program of its own that names nothing, so its unused parameter is reported.
    let dir = repo().join("tests/lint/unused_parameter/platform");
    let levels = [("unused_parameter", Level::Warn)];
    let main = dir.join("main.jai");
    let (lints, text) = lint(&main, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &main));
    let linux = dir.join("linux/window.jai");
    let (lints, text) = lint(&linux, &levels);

    assert_eq!(lints.len(), 1);
    test_support::assert_snapshot_in!(
        &dir.join("linux"),
        "window",
        rendered(&lints, &text, &linux)
    );
}

#[test]
fn runs_in_one_process_share_no_state() {
    // `a/win.jai` has an unused parameter that `b/win.jai` (named, not loaded) also takes: a variant,
    // so no lint. Rewriting `b/win.jai` to other parameters and linting `a/win.jai` again
    // must see the new file, not what the first run read.
    let root = TempDir::new("jailint-runs");

    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::create_dir_all(root.join("b")).unwrap();
    let a = root.join("a/win.jai");
    let b = root.join("b/win.jai");

    std::fs::write(
        &a,
        "#if false {\n    #load \"../b/win.jai\";\n}\n\nset_title :: (w: int, title: string) -> int {\n    return w;\n}\n\nmain :: () {\n    x := set_title(1, \"t\");\n    if x == 99 return;\n}\n",
    )
    .unwrap();
    std::fs::write(
        &b,
        "set_title :: (w: int, title: string) -> int {\n    return title.count + w;\n}\n",
    )
    .unwrap();
    let levels = [("unused_parameter", Level::Warn)];
    let (first, text) = lint(&a, &levels);

    assert!(first.is_empty(), "{}", rendered(&first, &text, &a));
    std::fs::write(
        &b,
        "set_title :: (w: int, name: string, extra: int) -> int {\n    return w + extra + name.count;\n}\n",
    )
    .unwrap();
    let (second, _) = lint(&a, &levels);

    assert_eq!(second.len(), 1, "{second:?}");
    assert!(second[0].message.contains("title"));
}

#[test]
fn cognitive_complexity_limit_comes_from_the_settings() {
    let file = repo().join("tests/lint/cognitive_complexity/good.jai");
    let levels = [("cognitive_complexity", Level::Warn)];
    let config = |limit| Config {
        max_complexity: Some(limit),
        ..Config::default()
    };
    let (lints, _) = lint_with(&file, &levels, config(20));

    assert_eq!(lints.len(), 1, "{lints:?}");
    assert!(
        lints[0]
            .message
            .contains("complexity of 21, past the limit of 20")
    );
    let (lints, _) = lint_with(&file, &levels, config(21));

    assert!(lints.is_empty(), "{lints:?}");
}

#[test]
fn parameter_limits_come_from_the_settings() {
    let args = repo().join("tests/lint/too_many_arguments/good.jai");
    let levels = [("too_many_arguments", Level::Warn)];
    let config = |limit| Config {
        max_arguments: Some(limit),
        ..Config::default()
    };
    // `seven` takes seven parameters and `draw` two.
    let (lints, _) = lint_with(&args, &levels, config(6));

    assert_eq!(lints.len(), 1, "{lints:?}");
    assert!(
        lints[0]
            .message
            .contains("takes 7 parameters, past the limit of 6")
    );
    let (lints, _) = lint_with(&args, &levels, config(7));

    assert!(lints.is_empty(), "{lints:?}");

    let bools = repo().join("tests/lint/excessive_bools/good.jai");
    let levels = [("excessive_bools", Level::Warn)];
    let config = |limit| Config {
        max_bools: Some(limit),
        ..Config::default()
    };
    let (lints, _) = lint_with(&bools, &levels, config(2));

    assert_eq!(lints.len(), 1, "{lints:?}");
    assert!(
        lints[0]
            .message
            .contains("takes 3 `bool` parameters, past the limit of 2")
    );
    let (lints, _) = lint_with(&bools, &levels, config(3));

    assert!(lints.is_empty(), "{lints:?}");
}

#[test]
fn stack_array_limit_comes_from_the_settings() {
    let file = repo().join("tests/lint/large_stack_array/bad.jai");
    let levels = [("large_stack_array", Level::Warn)];
    let config = |limit| Config {
        max_stack_array_bytes: Some(limit),
        ..Config::default()
    };
    // `scratch` takes a MiB and `pixels` 40,000 bytes.
    let (lints, _) = lint_with(&file, &levels, config(30_000));

    assert_eq!(lints.len(), 2, "{lints:?}");
    let (lints, _) = lint_with(&file, &levels, config(65_536));

    assert_eq!(lints.len(), 1, "{lints:?}");
    assert!(
        lints[0]
            .message
            .contains("is 1 MiB on the stack, past the limit of 64 KiB")
    );
    let (lints, _) = lint_with(&file, &levels, config(1 << 20));

    assert!(lints.is_empty(), "{lints:?}");
}

#[test]
fn lifetime_regions_views_copies_and_nested_generations() {
    let case = repo().join("tests/lint/pointer_lifetime");
    let bad = case.join("regions-bad.jai");
    let (lints, text) = lint(&bad, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 18, "{}", rendered(&lints, &text, &bad));
    test_support::assert_snapshot_in!(&case, "regions", rendered(&lints, &text, &bad));
    let good = case.join("regions-good.jai");
    let (lints, text) = lint(&good, &[("pointer_lifetime", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
}

#[test]
fn lifetime_array_borrowed_from_a_view_owns_nothing() {
    let good = repo().join("tests/lint/pointer_lifetime/borrowed-array-good.jai");
    let (lints, text) = lint(
        &good,
        &[
            ("use_after_free", Level::Warn),
            ("double_free", Level::Warn),
        ],
    );

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
}

#[test]
fn lifetime_parameter_summaries_compose_fields_allocators_and_recursion() {
    let case = repo().join("tests/lint/pointer_lifetime");
    let bad = case.join("summaries-bad.jai");
    let (lints, text) = lint(&bad, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 7, "{}", rendered(&lints, &text, &bad));
    assert!(
        lints
            .iter()
            .any(|l| l.message.contains("truncated in the middle"))
    );
    assert!(lints.iter().all(|l| l.secondary.len() <= 9));
    test_support::assert_snapshot_in!(&case, "summaries", rendered(&lints, &text, &bad));
    let good = case.join("summaries-good.jai");
    let (lints, text) = lint(&good, &[("pointer_lifetime", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
}

#[test]
fn lifetime_summaries_work_when_a_module_is_checked_alone() {
    let case = repo().join("tests/lint/pointer_lifetime/summary-module");
    let file = case.join("module.jai");
    let (lints, text) = lint(&file, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &file));
    test_support::assert_snapshot_in!(&case, "module", rendered(&lints, &text, &file));
}

#[test]
fn lifetime_resource_migration_preserves_existing_cases() {
    let mut failures = Vec::new();

    for (rule, expected) in [
        ("use_after_free", 17),
        ("double_free", 6),
        ("returned_local_address", 5),
        ("temp_storage_escape", 3),
    ] {
        let case = repo().join("tests/lint").join(rule);

        for (file, count) in [("bad.jai", expected), ("good.jai", 0)] {
            let path = case.join(file);
            let (lints, text) = lint(&path, &[(rule, Level::Warn)]);

            if lints.len() != count {
                failures.push(format!(
                    "{rule}/{file}: expected {count}, got {}\n{}",
                    lints.len(),
                    rendered(&lints, &text, &path)
                ));
            }
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn lifetime_resources_cover_cleanup_scopes_watermarks_and_handles() {
    let case = repo().join("tests/lint/pointer_lifetime/resources");
    let levels = [
        ("use_after_free", Level::Warn),
        ("double_free", Level::Warn),
        ("returned_local_address", Level::Warn),
        ("temp_storage_escape", Level::Warn),
    ];
    let bad = case.join("bad.jai");
    let (lints, text) = lint(&bad, &levels);

    assert_eq!(
        lints.iter().filter(|l| l.rule == "use_after_free").count(),
        9,
        "{}",
        rendered(&lints, &text, &bad)
    );
    assert_eq!(lints.iter().filter(|l| l.rule == "double_free").count(), 3);
    assert_eq!(
        lints
            .iter()
            .filter(|l| l.rule == "returned_local_address")
            .count(),
        9
    );
    assert_eq!(
        lints
            .iter()
            .filter(|l| l.rule == "temp_storage_escape")
            .count(),
        1
    );
    test_support::assert_snapshot_in!(&case, "resources", rendered(&lints, &text, &bad));
    let good = case.join("good.jai");
    let (lints, text) = lint(&good, &levels);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
}

#[test]
fn lifetime_movements_preserve_element_identity() {
    let case = repo().join("tests/lint/pointer_lifetime/movement");
    let bad = case.join("bad.jai");
    let (lints, text) = lint(&bad, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 13, "{}", rendered(&lints, &text, &bad));
    test_support::assert_snapshot_in!(&case, "movement", rendered(&lints, &text, &bad));
    let good = case.join("good.jai");
    let (lints, text) = lint(&good, &[("pointer_lifetime", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
}

#[test]
fn lifetime_logical_slots_and_bounded_moves() {
    let case = repo().join("tests/lint/pointer_lifetime/movement");
    let bad = case.join("containers-bad.jai");
    let (lints, text) = lint(&bad, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 10, "{}", rendered(&lints, &text, &bad));
    test_support::assert_snapshot_in!(&case, "containers", rendered(&lints, &text, &bad));
    let good = case.join("containers-good.jai");
    let (lints, text) = lint(&good, &[("pointer_lifetime", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
}

#[test]
fn lifetime_iteration_and_resizable_migration() {
    for (rule, expected) in [("pointer_into_resizable", 4), ("remove_in_for", 4)] {
        let case = repo().join("tests/lint").join(rule);
        let bad = case.join("bad.jai");
        let (lints, text) = lint(&bad, &[(rule, Level::Warn)]);

        assert_eq!(lints.len(), expected, "{}", rendered(&lints, &text, &bad));
        let good = case.join("good.jai");
        let (lints, text) = lint(&good, &[(rule, Level::Warn)]);

        assert!(lints.is_empty(), "{}", rendered(&lints, &text, &good));
    }
}

#[test]
fn lifetime_fixed_array_views_distinguish_stack_from_persistent_literals() {
    let path = repo().join("tests/lint/pointer_lifetime/movement/stack-views.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start < text.find("good_persistent_literal").unwrap());
}

#[test]
fn lifetime_finite_targets_and_open_world_modes() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/calls.jai");
    let levels = [("pointer_lifetime", Level::Warn)];
    let (must, text) = lint(&path, &levels);

    assert_eq!(must.len(), 4, "{}", rendered(&must, &text, &path));
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 9, "{}", rendered(&strict, &text, &path));
    test_support::assert_snapshot_in!(
        path.parent().unwrap(),
        "must-calls",
        rendered(&must, &text, &path)
    );
    test_support::assert_snapshot_in!(
        path.parent().unwrap(),
        "strict-calls",
        rendered(&strict, &text, &path)
    );
}

#[test]
fn lifetime_strict_resources_and_foreign_contracts() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/resources.jai");
    let levels = [
        ("use_after_free", Level::Warn),
        ("double_free", Level::Warn),
    ];
    let (must, text) = lint(&path, &levels);

    assert_eq!(must.len(), 4, "{}", rendered(&must, &text, &path));
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 9, "{}", rendered(&strict, &text, &path));
    test_support::assert_snapshot_in!(
        path.parent().unwrap(),
        "must-resources",
        rendered(&must, &text, &path)
    );
    test_support::assert_snapshot_in!(
        path.parent().unwrap(),
        "strict-resources",
        rendered(&strict, &text, &path)
    );
}

#[test]
fn lifetime_allocator_backing_is_inferred_from_selected_returns() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/backing.jai");
    let (lints, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start < text.find("metadata_is_not_backing").unwrap())
    );
}

#[test]
fn lifetime_started_borrowers_end_at_completion() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/tasks.jai");
    let levels = [
        ("use_after_free", Level::Warn),
        ("returned_local_address", Level::Warn),
    ];
    let (lints, text) = lint(&path, &levels);

    assert_eq!(lints.len(), 3, "{}", rendered(&lints, &text, &path));
    let good = text.find("good_finish").unwrap();

    assert!(
        lints.iter().all(|l| l.start < good),
        "{}",
        rendered(&lints, &text, &path)
    );
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 6, "{}", rendered(&strict, &text, &path));
    test_support::assert_snapshot_in!(
        path.parent().unwrap(),
        "strict-tasks",
        rendered(&strict, &text, &path)
    );
}

#[test]
fn lifetime_stdlib_thread_retains_data_until_successful_wait() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/thread.jai");
    let (lints, text) = lint(
        &path,
        &[
            ("use_after_free", Level::Warn),
            ("returned_local_address", Level::Warn),
        ],
    );

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start < text.find("finish_first").unwrap());
}

#[test]
fn lifetime_strict_witnesses_count_alternatives_and_bound_loops() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/paths.jai");
    let levels = [("pointer_lifetime", Level::Warn)];
    let (must, text) = lint(&path, &levels);

    assert!(must.is_empty(), "{}", rendered(&must, &text, &path));
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 2, "{}", rendered(&strict, &text, &path));
    assert!(
        strict[0].message.contains("1 other bad path"),
        "{}",
        strict[0].message
    );
    assert!(
        strict[1]
            .message
            .contains("infinitely many additional bad walks"),
        "{}",
        strict[1].message
    );
    test_support::assert_snapshot_in!(
        path.parent().unwrap(),
        "strict-paths",
        rendered(&strict, &text, &path)
    );
}

#[test]
fn lifetime_demand_summaries_follow_imported_returned_procedures() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/import-targets.jai");
    let (lints, text) = lint(&path, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_recursive_reach_uses_a_prefix_antichain() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/recursive-reach.jai");
    let levels = [("pointer_lifetime", Level::Warn)];
    let (must, text) = lint(&path, &levels);

    assert!(must.is_empty(), "{}", rendered(&must, &text, &path));
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 1, "{}", rendered(&strict, &text, &path));
}

#[test]
fn lifetime_context_selection_and_indexed_return_contracts() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/context-and-results.jai");
    let levels = [
        ("returned_local_address", Level::Warn),
        ("temp_storage_escape", Level::Warn),
    ];
    let (findings, text) = lint(&path, &levels);

    assert_eq!(findings.len(), 4, "{}", rendered(&findings, &text, &path));
    assert!(
        findings
            .iter()
            .all(|f| f.start > text.find("escaping ::").unwrap()),
        "{}",
        rendered(&findings, &text, &path)
    );
}

#[test]
fn lifetime_readonly_addresses_preserve_proofs_without_trusting_opaque_writes() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/readonly-addresses.jai");
    let (findings, text) = lint(&path, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(findings.len(), 1, "{}", rendered(&findings, &text, &path));
    assert!(findings[0].start < text.find("safe ::").unwrap());
}

#[test]
fn lifetime_descriptor_values_keep_header_and_data_owners_distinct() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/descriptor-values.jai");
    let (findings, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(findings[0].start > text.find("data_dies ::").unwrap());
}

#[test]
fn lifetime_intrinsics_have_selected_memory_effects_in_strict_mode() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/intrinsic-effects.jai");
    let (findings, text) = lint_with(
        &path,
        &[("use_after_free", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(findings[0].start > text.find("bad ::").unwrap());
}

#[test]
fn lifetime_any_spills_follow_local_holders_and_still_reject_escapes() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/any-holders.jai");
    let (findings, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(
        findings
            .iter()
            .all(|f| f.start > text.find("returned_holder ::").unwrap())
    );
}

#[test]
fn lifetime_global_targets_include_initializers_and_all_writers_but_keep_exposure_open() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/global-targets.jai");
    let levels = [("pointer_lifetime", Level::Warn)];
    let (must, text) = lint(&path, &levels);

    assert_eq!(must.len(), 1, "{}", rendered(&must, &text, &path));
    let (strict, text) = lint_with(
        &path,
        &levels,
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 3, "{}", rendered(&strict, &text, &path));
}

#[test]
fn lifetime_intrinsic_worker_reads_respect_positive_and_zero_counts() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/intrinsic-workers.jai");
    let (findings, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(findings[0].start < text.find("good ::").unwrap());
    assert!(findings[1].start > text.find("bad_writer ::").unwrap());
    assert!(findings[1].start < text.find("good_writer ::").unwrap());
}

#[test]
fn lifetime_temporary_destinations_share_reset_but_do_not_extend_stack_storage() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/temporary-destinations.jai");
    let (findings, text) = lint(
        &path,
        &[
            ("temp_storage_escape", Level::Warn),
            ("returned_local_address", Level::Warn),
        ],
    );

    assert_eq!(findings.len(), 3, "{}", rendered(&findings, &text, &path));
    assert!(
        findings
            .iter()
            .all(|f| f.start > text.find("bad_heap_destination ::").unwrap())
    );
}

#[test]
fn lifetime_output_temporaries_are_checked_in_the_actual_destination_context() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/output-temporaries.jai");
    let (findings, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(findings.len(), 5, "{}", rendered(&findings, &text, &path));
    assert!(
        findings
            .iter()
            .all(|f| f.start > text.find("bad_return ::").unwrap())
    );
    let (strict, text) = lint_with(
        &path,
        &[("temp_storage_escape", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 9, "{}", rendered(&strict, &text, &path));
    let (stack, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(stack.len(), 1, "{}", rendered(&stack, &text, &path));
    assert!(stack[0].start > text.find("fill_stack_address ::").unwrap());
}

#[test]
fn lifetime_nested_handle_close_preserves_the_enclosing_allocation() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/nested-handles.jai");

    for mode in [
        jacket_config::LifetimeMode::Must,
        jacket_config::LifetimeMode::Strict,
    ] {
        let (findings, text) = lint_with(
            &path,
            &[
                ("use_after_free", Level::Warn),
                ("double_free", Level::Warn),
            ],
            Config {
                lifetime_mode: Some(mode),
                ..Config::default()
            },
        );

        assert_eq!(findings.len(), 1, "{}", rendered(&findings, &text, &path));
        assert!(findings[0].start > text.find("bad_direct ::").unwrap());
    }
}


#[test]
fn lifetime_fresh_generations_replace_headers_without_reviving_old_aliases() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/generations.jai");

    for mode in [
        jacket_config::LifetimeMode::Must,
        jacket_config::LifetimeMode::Strict,
    ] {
        let (findings, text) = lint_with(
            &path,
            &[
                ("use_after_free", Level::Warn),
                ("double_free", Level::Warn),
            ],
            Config {
                lifetime_mode: Some(mode),
                ..Config::default()
            },
        );

        assert_eq!(
            findings.len(),
            if mode == jacket_config::LifetimeMode::Strict {
                2
            } else {
                1
            },
            "{}",
            rendered(&findings, &text, &path)
        );
        assert!(
            findings
                .iter()
                .all(|f| f.start > text.find("bad_old_alias ::").unwrap())
        );
    }
}


#[test]
fn lifetime_allocator_queries_observe_addresses_without_reading_old_storage() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/allocator-queries.jai");
    let (findings, text) = lint_with(
        &path,
        &[
            ("pointer_lifetime", Level::Warn),
            ("use_after_free", Level::Warn),
        ],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(
        findings
            .iter()
            .all(|f| f.start > text.find("bad_resize ::").unwrap())
    );
    assert!(
        findings
            .iter()
            .any(|f| f.start > text.find("bad_query_read ::").unwrap())
    );
}


#[test]
fn lifetime_moved_addresses_require_a_memory_access_for_physical_storage() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/moved-addresses.jai");

    for mode in [
        jacket_config::LifetimeMode::Must,
        jacket_config::LifetimeMode::Strict,
    ] {
        let (findings, text) = lint_with(
            &path,
            &[("pointer_lifetime", Level::Warn)],
            Config {
                lifetime_mode: Some(mode),
                ..Config::default()
            },
        );

        assert_eq!(findings.len(), 1, "{}", rendered(&findings, &text, &path));
        assert!(findings[0].start > text.find("bad_moved_read ::").unwrap());
    }
}


#[test]
fn lifetime_pointer_values_are_distinct_from_memory_reads_in_direct_and_indirect_calls() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/pointer-values.jai");
    let (findings, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(findings.iter().all(|f| {
        f.start > text.find("bad_read ::").unwrap()
            && f.start < text.find("safe_indirect ::").unwrap()
            || f.start > text.find("bad_indirect ::").unwrap()
                && f.start < text.find("safe_copied_value ::").unwrap()
    }));
    let (strict, text) = lint_with(
        &path,
        &[("use_after_free", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(strict.len(), 3, "{}", rendered(&strict, &text, &path));
}

#[test]
fn lifetime_stdlib_destructors_preserve_caller_owned_headers() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/stdlib-headers.jai");
    let (findings, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(findings.len(), 1, "{}", rendered(&findings, &text, &path));
    assert!(
        findings[0].start > text.find("bad_header ::").unwrap()
            && findings[0].start < text.find("safe_array_reuse ::").unwrap()
    );
}

#[test]
fn lifetime_pushed_context_copy_does_not_outlive_its_scoped_borrow() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/context-holders.jai");
    let (findings, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(findings.len(), 3, "{}", rendered(&findings, &text, &path));
    assert!(findings[0].start > text.find("bad_caller_context ::").unwrap());
    assert!(findings[0].start < text.find("safe_cleared_global_container ::").unwrap());
    assert!(findings[1].start > text.find("bad_retained_global_container ::").unwrap());
    assert!(findings[1].start < text.find("safe_qualified_global_container ::").unwrap());
    assert!(findings[2].start > text.find("bad_qualified_global_container ::").unwrap());
}

#[path = "rules/return_contracts.rs"]
mod return_contracts;

#[path = "rules/accuracy.rs"]
mod accuracy;

#[path = "rules/diagnostic_ranges.rs"]
mod diagnostic_ranges;

#[path = "rules/failed_bodies.rs"]
mod failed_bodies;

#[path = "rules/lifetime_flow.rs"]
mod lifetime_flow;

#[path = "rules/lifetime_returns.rs"]
mod lifetime_returns;

#[path = "rules/fix_previews.rs"]
mod fix_previews;

#[path = "rules/magic_number.rs"]
mod magic_number;

#[path = "rules/freestanding.rs"]
mod freestanding;
