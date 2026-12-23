//! The fixes of the rules `jaic` owns that remove or move a declaration or a note: what each
//! edit leaves behind, and which of them `--fix` applies.
//!
//! Ours: the edits `jailint` proposes for `unused_private_declaration`, `unreachable_declaration`
//! and `unused_note`.
use std::path::Path;

use jailint::config::Config;
use jailint::driver::{Options, run};
use jailint::{Fix, Level, Lint};
use test_support::TempDir;

/// The lints of `rule` in `text` (a program of one file), and the text with `fix` applied.
fn lint_one(rule: &str, text: &str) -> Vec<Lint> {
    let dir = TempDir::new("meaning-fixes");
    let file = dir.join("main.jai");

    std::fs::write(&file, text).unwrap();
    let mut config = Config {
        root: dir.to_path_buf(),
        ..Config::default()
    };

    config.levels.rules.insert(rule.into(), Level::Warn);
    let outcome = run(&options(&file, config));

    assert!(outcome.incomplete.is_empty(), "{:?}", outcome.incomplete);
    outcome
        .lints
        .into_iter()
        .filter(|l| l.rule == rule)
        .collect()
}

fn options(file: &Path, config: Config) -> Options {
    Options {
        compiler_options: jaic::sema::Options::host(),
        source: None,
        paths: vec![file.to_path_buf()],
        import_dirs: Vec::new(),
        add_sources: Vec::new(),
        limits: jaic::ide::lint_compile::CheckLimits::new(
            jaic::ide::lint_compile::CheckLimits::DEFAULT_EVAL_STEPS,
            0.0,
        ),
        library: false,
        overlay: std::collections::BTreeMap::new(),
        stdlib: test_support::repo::stdlib(),
        config,
        jobs: 1,
        verbose: false,
    }
}

fn applied(text: &str, fix: &Fix) -> String {
    jailint::fix::apply_edits(text, fix.edits.clone())
}

const PRIVATE: &str = "#import \"Basic\";

#scope_file

// Doubles its argument.
double :: (n: int) -> int {
    return n * 2;
}

LIMIT :: 64;

main :: () {
    print(\"hi\\n\");
}
";

#[test]
fn deleting_a_private_declaration_takes_its_comment_and_one_blank_line() {
    let lints = lint_one("unused_private_declaration", PRIVATE);
    let double = lints
        .iter()
        .find(|l| l.message.contains("`double`"))
        .unwrap();
    let fix = double.fix.as_ref().unwrap();

    assert_eq!(fix.title, "delete the unused `double`");
    assert!(fix.machine_applicable);
    assert_eq!(
        applied(PRIVATE, fix),
        "#import \"Basic\";

#scope_file

LIMIT :: 64;

main :: () {
    print(\"hi\\n\");
}
"
    );
}

#[test]
fn exporting_a_private_declaration_restores_the_scope_after_it() {
    let lints = lint_one("unused_private_declaration", PRIVATE);
    let limit = lints
        .iter()
        .find(|l| l.message.contains("`LIMIT`"))
        .unwrap();

    // `--fix` applies the deletion only.
    assert!(limit.fix.as_ref().unwrap().machine_applicable);
    let [export] = limit.alternatives.as_slice() else {
        panic!("{:?}", limit.alternatives);
    };

    assert_eq!(export.title, "export `LIMIT` with `#scope_export`");
    assert!(!export.machine_applicable);
    assert_eq!(
        applied(PRIVATE, export),
        "#import \"Basic\";

#scope_file

// Doubles its argument.
double :: (n: int) -> int {
    return n * 2;
}

#scope_export

LIMIT :: 64;

#scope_file

main :: () {
    print(\"hi\\n\");
}
"
    );
}

#[test]
fn a_variable_set_from_a_call_is_not_deleted_by_fix() {
    let text = "#import \"Basic\";

#scope_file

stamp :: () -> int { return 1; }
started := stamp();

main :: () {
    stamp();
    print(\"hi\\n\");
}
";
    let lints = lint_one("unused_private_declaration", text);
    let [started] = lints.as_slice() else {
        panic!("{lints:?}");
    };

    assert!(started.message.contains("`started`"));
    assert!(!started.fix.as_ref().unwrap().machine_applicable);
}

#[test]
fn an_unreachable_declaration_can_be_deleted_in_the_editor_only() {
    let text = "used :: () {}

// Nothing calls it.
unused :: () {}

main :: () { used(); }
";
    let lints = lint_one("unreachable_declaration", text);
    let [unused] = lints.as_slice() else {
        panic!("{lints:?}");
    };
    let fix = unused.fix.as_ref().unwrap();

    assert_eq!(fix.title, "delete the unreachable `unused`");
    assert!(!fix.machine_applicable);
    assert_eq!(
        applied(text, fix),
        "used :: () {}

main :: () { used(); }
"
    );
}

#[test]
fn an_unread_note_can_be_removed_in_the_editor_only() {
    let text = "Config :: struct {
    port: int; @json
}
main :: () {}
";
    let lints = lint_one("unused_note", text);
    let [note] = lints.as_slice() else {
        panic!("{lints:?}");
    };
    let fix = note.fix.as_ref().unwrap();

    assert_eq!(fix.title, "remove the note `@json`");
    assert!(!fix.machine_applicable);
    assert_eq!(
        applied(text, fix),
        "Config :: struct {
    port: int;
}
main :: () {}
"
    );
}

const STALE: &str = "main :: () {
    // jailint: allow(bool_comparison)
    x := 1;
    y := 2; // jailint: allow(bool_comparison, double_free)
}
";

#[test]
fn a_stale_suppression_comment_is_removed_whole_or_by_name() {
    let lints = lint_one("unused_suppression", STALE);
    let fixes: Vec<(&str, &Fix)> = lints
        .iter()
        .map(|l| (l.message.as_str(), l.fix.as_ref().unwrap()))
        .collect();
    let [alone, first, second] = fixes.as_slice() else {
        panic!("{lints:?}");
    };

    assert_eq!(alone.1.title, "remove the suppression comment");
    assert_eq!(
        applied(STALE, alone.1),
        "main :: () {
    x := 1;
    y := 2; // jailint: allow(bool_comparison, double_free)
}
"
    );
    assert_eq!(first.1.title, "remove `bool_comparison` from the list");
    assert_eq!(
        applied(STALE, first.1),
        STALE.replace("allow(bool_comparison, double_free)", "allow(double_free)")
    );
    assert_eq!(second.1.title, "remove `double_free` from the list");
    assert_eq!(
        applied(STALE, second.1),
        STALE.replace(
            "allow(bool_comparison, double_free)",
            "allow(bool_comparison)"
        )
    );
    assert!(fixes.iter().all(|(_, f)| f.machine_applicable));
}

#[test]
fn a_comment_that_trails_code_leaves_the_code_and_a_reason_stays() {
    let text = "main :: () {
    x := 1; // jailint: allow(bool_comparison)
    y := 2; // jailint: allow(bool_comparison) the reason
}
";
    let lints = lint_one("unused_suppression", text);
    let [trailing, with_reason] = lints.as_slice() else {
        panic!("{lints:?}");
    };

    assert_eq!(
        applied(text, trailing.fix.as_ref().unwrap()),
        text.replace("x := 1; // jailint: allow(bool_comparison)", "x := 1;")
    );
    // The words explain the comment: nothing offers to throw them away.
    assert!(with_reason.fix.is_none());
}

#[test]
fn a_private_declaration_under_a_static_if_is_judged_like_one_beside_it() {
    let text = "#scope_file

#if true {
    #if true {
        LIMIT :: 64;
    } else {
        OTHER :: 1;
    }
}

main :: () { }
";
    let lints = lint_one("unused_private_declaration", text);

    assert_eq!(lints.len(), 2, "{lints:?}");
}

#[test]
fn an_unreachable_declaration_under_a_static_if_is_reported() {
    let text = "#if true {
    unused :: () { }
}

main :: () { }
";
    let lints = lint_one("unreachable_declaration", text);

    assert_eq!(lints.len(), 1, "{lints:?}");
}

#[test]
fn a_parameter_a_local_shadows_is_unused() {
    let text = "f :: (dest: int, value: int) -> int {
    dest := value + 1;
    return dest;
}

g :: (seed: int) -> int {
    seed := seed + 1;
    return seed;
}

main :: () { f(1, 2); g(1); }
";
    let lints = lint_one("unused_parameter", text);

    assert_eq!(lints.len(), 1, "{lints:?}");
}

#[test]
fn a_procedure_nested_in_another_is_no_variant_of_one_at_file_scope() {
    let text = "show :: (a: int) -> int { return 0; }

outer :: () -> int {
    show :: (a: string) -> int { return a.count; }
    return show(\"x\");
}

main :: () { show(1); outer(); }
";
    let lints = lint_one("unused_parameter", text);

    assert_eq!(lints.len(), 1, "{lints:?}");
}

#[test]
fn a_procedure_under_a_static_if_has_its_parameters_judged() {
    let text = "#if true {
    f :: (a: int, b: int) -> int { return a; }
}

g :: () {
    #if true {
        h :: (c: int, d: int) -> int { return c; }
    }
    h(1, 2);
}

main :: () { f(1, 2); g(); }
";
    let lints = lint_one("unused_parameter", text);

    assert_eq!(lints.len(), 2, "{lints:?}");
}

#[test]
fn a_suppression_is_not_stale_where_the_unused_import_rule_could_not_judge() {
    let text = "#import \"Sort\"; // jailint: allow(unused_import)

never_called :: (x: $T) -> T { return x; }

main :: () {}
";
    let lints = lint_one("unused_suppression", text);

    assert!(lints.is_empty(), "{lints:?}");
}
