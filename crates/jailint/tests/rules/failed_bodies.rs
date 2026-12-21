//! A body that failed to check partway keeps what the compiler recorded before the failure: a
//! rule that judges one statement or loop at a time runs on those that end before it, and
//! leaves alone what the failure cut short or what comes after it.
use super::*;

/// Lints a procedure whose body fails at `nothing_called_this(n)`, between `before` and `after`
/// (both hold the same case), with only `rule` on: one finding, in `before`.
fn runs_before_a_failure(rule: &str, prelude: &str, before: &str, after: &str) {
    let dir = TempDir::new(&format!("jailint-failed-{rule}"));
    let path = dir.join("failed.jai");
    let source = format!(
        "#import \"Basic\";\n{prelude}\nbroken :: (n: int) {{\n{before}\n    nothing_called_this(n);\n{after}\n}}\nmain :: () {{ broken(1); }}\n"
    );

    std::fs::write(&path, &source).unwrap();

    let (lints, text) = lint_failing(&path, &[(rule, Level::Warn)]);
    let failure = text.find("nothing_called_this").unwrap();

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(
        lints[0].start < failure,
        "{}",
        rendered(&lints, &text, &path)
    );
}

#[test]
fn dropped_result_runs_before_a_failure() {
    runs_before_a_failure(
        "dropped_result",
        "parse :: (text: string) -> int, bool {\n    return 0, false;\n}\n",
        "    first := parse(\"x\");",
        "    second := parse(\"y\");",
    );
}

#[test]
fn redundant_alias_runs_before_a_failure() {
    runs_before_a_failure(
        "redundant_alias",
        "",
        "    raw := n * 3;\n    total := raw;\n    total += 1;\n    print(\"%\\n\", total);",
        "    raw2 := n * 3;\n    total2 := raw2;\n    total2 += 1;\n    print(\"%\\n\", total2);",
    );
}

#[test]
fn range_past_count_runs_before_a_failure() {
    runs_before_a_failure(
        "range_past_count",
        "",
        "    names := string.[\"a\", \"b\"];\n    for i: 0..names.count {\n        print(\"%\\n\", names[i]);\n    }",
        "    more := string.[\"a\", \"b\"];\n    for j: 0..more.count {\n        print(\"%\\n\", more[j]);\n    }",
    );
}

#[test]
fn index_only_loop_runs_before_a_failure() {
    runs_before_a_failure(
        "index_only_loop",
        "",
        "    xs := int.[1, 2];\n    total := 0;\n    for i: 0..xs.count - 1 {\n        total += xs[i];\n    }\n    print(\"%\\n\", total);",
        "    ys := int.[1, 2];\n    total2 := 0;\n    for j: 0..ys.count - 1 {\n        total2 += ys[j];\n    }\n    print(\"%\\n\", total2);",
    );
}

#[test]
fn modified_range_bound_runs_before_a_failure() {
    runs_before_a_failure(
        "modified_range_bound",
        "",
        "    m := n;\n    for 0..m - 1 {\n        m -= 1;\n    }",
        "    k := n;\n    for 0..k - 1 {\n        k -= 1;\n    }",
    );
}

#[test]
fn shadowed_it_runs_before_a_failure() {
    runs_before_a_failure(
        "shadowed_it",
        "",
        "    rows := int.[1, 2];\n    for rows {\n        for 0..it print(\"%\", it);\n        print(\" row %\\n\", it);\n    }",
        "    more := int.[1, 2];\n    for more {\n        for 0..it print(\"%\", it);\n        print(\" row %\\n\", it);\n    }",
    );
}

#[test]
fn manual_index_counter_runs_before_a_failure() {
    runs_before_a_failure(
        "manual_index_counter",
        "",
        "    names := string.[\"a\", \"b\"];\n    c := 0;\n    for names {\n        print(\"% %\\n\", c, it);\n        c += 1;\n    }",
        "    more := string.[\"a\", \"b\"];\n    d := 0;\n    for more {\n        print(\"% %\\n\", d, it);\n        d += 1;\n    }",
    );
}

#[test]
fn unused_result_runs_before_a_failure() {
    runs_before_a_failure(
        "unused_result",
        "#import \"String\";\n",
        "    line := \"  hello  \";\n    trim(line);",
        "    other := \"  hello  \";\n    trim(other);",
    );
}

#[test]
fn a_loop_the_failure_cuts_short_is_left_alone() {
    // The failure is inside the loop: what the loop's body did before it was checked, but the
    // loop as a whole was not.
    let dir = TempDir::new("jailint-failed-inside");
    let path = dir.join("failed.jai");

    std::fs::write(
        &path,
        "#import \"Basic\";\n\
         broken :: (n: int) {\n\
         \x20   xs := int.[1, 2];\n\
         \x20   total := 0;\n\
         \x20   for i: 0..xs.count - 1 {\n\
         \x20       total += xs[i];\n\
         \x20       nothing_called_this(i);\n\
         \x20   }\n\
         \x20   print(\"%\\n\", total);\n\
         }\n\
         main :: () { broken(1); }\n",
    )
    .unwrap();

    let (lints, text) = lint_failing(&path, &[("index_only_loop", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}

#[test]
fn rules_that_need_the_whole_body_stay_quiet_in_a_body_that_failed() {
    // `leaked_allocation` judges what happens to `buffer` until the end of the body, which a
    // failure hides.
    let dir = TempDir::new("jailint-failed-whole");
    let path = dir.join("failed.jai");

    std::fs::write(
        &path,
        "#import \"Basic\";\n\
         broken :: () {\n\
         \x20   buffer := alloc(64);\n\
         \x20   nothing_called_this(buffer);\n\
         \x20   free(buffer);\n\
         }\n\
         main :: () { broken(); }\n",
    )
    .unwrap();

    let (lints, text) = lint_failing(
        &path,
        &[
            ("leaked_allocation", Level::Warn),
            ("unclosed_resource", Level::Warn),
            ("uninit_read", Level::Warn),
        ],
    );

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}
