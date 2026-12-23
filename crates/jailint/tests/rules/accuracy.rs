use super::*;

#[test]
fn lifetime_local_fixed_views_only_escape_when_their_holder_does() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/local-fixed-views.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("bad_view").unwrap());
}

#[test]
fn lifetime_temporary_release_help_describes_the_reset() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/reset-help.jai");
    let (lints, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(
        lints[0]
            .help
            .as_deref()
            .unwrap()
            .contains("use it before the reset")
    );
}

#[test]
fn lifetime_conditional_growth_wrappers_have_a_strict_witness() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/conditional-growth.jai");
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
fn lifetime_destroy_labels_the_original_allocation() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/destroy-origin.jai");
    let (lints, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    let origin = lints[0]
        .secondary
        .iter()
        .find(|s| s.message == "storage derived here")
        .unwrap();

    assert_eq!(&text[origin.start..origin.end], "New(Box)");
}

#[test]
fn lifetime_counted_loops_exclude_zero_iteration_bypasses() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/counted-growth.jai");

    for mode in [
        jacket_config::LifetimeMode::Must,
        jacket_config::LifetimeMode::Strict,
    ] {
        let (lints, text) = lint_with(
            &path,
            &[("pointer_lifetime", Level::Warn)],
            Config {
                lifetime_mode: Some(mode),
                ..Config::default()
            },
        );

        assert_eq!(
            lints.len(),
            if mode == jacket_config::LifetimeMode::Must {
                1
            } else {
                4
            },
            "{}",
            rendered(&lints, &text, &path)
        );
        assert!(lints[0].start < text.find("empty_range").unwrap());
        assert!(
            lints
                .iter()
                .all(|l| l.start < text.find("empty_range").unwrap()
                    || l.start > text.find("few_adds").unwrap())
        );
    }
}

#[test]
fn lifetime_growth_chains_label_calls_instead_of_element_stores() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/growth-chain.jai");
    let (lints, text) = lint(&path, &[("pointer_lifetime", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    let labels: Vec<_> = lints[0]
        .secondary
        .iter()
        .filter(|s| s.message == "invalidation inferred through this call")
        .collect();

    assert!(!labels.is_empty(), "{}", rendered(&lints, &text, &path));
    assert!(
        labels
            .iter()
            .all(|s| !s.text[s.start..s.end].contains(" = ")),
        "{}",
        rendered(&lints, &text, &path)
    );
}

#[test]
fn lifetime_possible_temporary_results_are_checked_at_the_caller() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/temporary-result-summary.jai");
    let levels = [("temp_storage_escape", Level::Warn)];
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
    assert!(strict[0].start > text.find("retain_result").unwrap());
}

#[test]
fn lifetime_repeated_branches_do_not_repeat_identical_witness_labels() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/counted-growth.jai");
    let (lints, text) = lint_with(
        &path,
        &[("pointer_lifetime", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 4, "{}", rendered(&lints, &text, &path));

    for lint in lints {
        let mut seen = jaic::fxhash::HashSet::default();

        for label in lint.secondary {
            assert!(
                seen.insert((label.path, label.start, label.end, label.message)),
                "duplicate witness label"
            );
        }
    }
}

#[test]
fn lifetime_entrypoint_storage_lasts_until_process_exit() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/entrypoint-retention.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(!lints.iter().any(|l| text[l.start..l.end].contains("outer")));
}

#[test]
fn lifetime_compile_time_results_are_frozen_before_the_run_ends() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/frozen-retention.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_runtime_calls_keep_ordinary_stack_lifetimes() {
    for name in [
        "mixed-run-retention",
        "frozen-callback-retention",
        "callable-entrypoint-retention",
    ] {
        let path = repo().join(format!("tests/lint/pointer_lifetime/strict/{name}.jai"));
        let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

        assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    }
}

#[test]
fn lifetime_frozen_results_still_reject_explicit_temporary_resets() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/frozen-reset-retention.jai");
    let (lints, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_entrypoint_temporaries_only_need_to_survive_until_process_exit() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/entrypoint-temporary-retention.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("retain ::").unwrap());
}

#[test]
fn lifetime_custom_runtimes_do_not_get_process_entry_lifetimes() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/entrypoint-retention.jai");
    let mut options = jaic::sema::Options::host();

    options.runtime_entry_point = false;
    let (lints, text) = lint_target(
        &path,
        &[("returned_local_address", Level::Warn)],
        Config::default(),
        options,
    );

    assert_eq!(lints.len(), 3, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_pointer_sinks_resolve_local_owners_without_trusting_rebinding() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/local-pointer-sink.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 3, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start > text.find("rebound_sink").unwrap()),
        "{}",
        rendered(&lints, &text, &path)
    );
}

#[test]
fn lifetime_expanded_storage_belongs_to_the_callers_block() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/expanded-storage.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start > text.find("bad_return").unwrap())
    );
}

#[test]
fn lifetime_pointer_field_results_keep_their_temporary_origin() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/temporary-buffer-result.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("keep ::").unwrap());
    let (uses, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(uses.len(), 1, "{}", rendered(&uses, &text, &path));
}

#[test]
fn lifetime_owned_array_elements_do_not_borrow_the_container() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/owned-popped-record.jai");
    let (lints, text) = lint(
        &path,
        &[
            ("pointer_lifetime", Level::Warn),
            ("pointer_into_resizable", Level::Warn),
        ],
    );

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_frozen_result_tracks_the_outer_call_after_argument_calls() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/frozen-composite-call.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_freeing_distinct_array_elements_is_not_double_free() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/distinct-array-frees.jai");
    let (lints, text) = lint(&path, &[("double_free", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("same_element ::").unwrap());
}

#[test]
fn lifetime_variadic_growth_is_not_unconditionally_an_invalidation() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/variadic-growth.jai");
    let rules = [
        ("pointer_lifetime", Level::Warn),
        ("pointer_into_resizable", Level::Warn),
    ];
    let (lints, text) = lint(&path, &rules);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_pointer_field_loads_do_not_use_future_writes() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/pointer-field-write-order.jai");
    let (lints, text) = lint(
        &path,
        &[
            ("temp_storage_escape", Level::Warn),
            ("returned_local_address", Level::Warn),
        ],
    );

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_ci_online_snapshot() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-online-snapshot.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
    let (lints, text) = lint_with(
        &path,
        &[("temp_storage_escape", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("keep ::").unwrap());
    let (lints, text) = lint_with(
        &path,
        &[("use_after_free", Level::Warn)],
        Config {
            lifetime_mode: Some(jacket_config::LifetimeMode::Strict),
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_ci_environment_fiber() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-environment-fiber/main.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("bad_saved =").unwrap());
}

#[test]
fn lifetime_ci_environment_entry_in_import_directory() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-environment-fiber/main.jai");
    let (lints, text) = lint_with(
        &path,
        &[
            ("temp_storage_escape", Level::Warn),
            ("unused_parameter", Level::Warn),
        ],
        Config {
            import_dirs: vec![path.parent().unwrap().to_path_buf()],
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("bad_saved =").unwrap());
}

#[test]
fn lifetime_module_main_keeps_ordinary_call_lifetimes() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-entry-module/module.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_ci_field_text_events() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-field-text-events/main.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start > text.find("record_bad ::").unwrap())
    );
    let (lints, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_ci_random_string_output() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-random-string-output.jai");
    let (lints, text) = lint(&path, &[("temp_storage_escape", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert!(lints[0].start > text.find("keep ::").unwrap());
    let (lints, text) = lint(&path, &[("use_after_free", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
}

#[test]
fn lifetime_ci_scoped_events_in_import_directory() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-field-text-events/main.jai");
    let (lints, text) = lint_with(
        &path,
        &[("temp_storage_escape", Level::Warn)],
        Config {
            import_dirs: vec![path.parent().unwrap().to_path_buf()],
            ..Config::default()
        },
    );

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start > text.find("record_bad ::").unwrap())
    );
}

#[test]
fn lifetime_ci_loop_heap_results() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-loop-heap-results.jai");

    for rule in ["use_after_free", "double_free"] {
        let (lints, text) = lint(&path, &[(rule, Level::Warn)]);

        assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
        assert!(lints[0].start > text.find("stale ::").unwrap());
    }
}

#[test]
fn lifetime_ci_thread_arrays() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-thread-array.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints
            .iter()
            .all(|l| l.start > text.find("unfinished ::").unwrap())
    );
}

#[test]
fn lifetime_ci_local_element_field() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/ci-local-element-field.jai");
    let (lints, text) = lint(&path, &[("returned_local_address", Level::Warn)]);

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(lints.iter().all(|l| l.start > text.find("bad ::").unwrap()));
}

#[test]
fn code_operand_roots_preserve_style_rule_ownership() {
    let path = repo().join("tests/compiler/semantics/code-roundtrip-attributes.jai");
    let levels = [
        ("redundant_alias", Level::Warn),
        ("unused_variable", Level::Warn),
    ];
    let mut options = jaic::sema::Options::host();

    options.os = jaic::target::TargetOs::MacOS;
    let (findings, text) = lint_target(&path, &levels, Config::default(), options);

    assert!(findings.is_empty(), "{}", rendered(&findings, &text, &path));
}

#[test]
fn ordinary_procedures_called_at_compile_time_still_get_style_diagnostics() {
    let root = TempDir::new("style-ordinary-compile-time-body");
    let path = root.join("main.jai");

    std::fs::write(
        &path,
        r"
ordinary :: () -> int {
    unused_local := 0;
    answer := 11;
    return answer;
}
VALUE :: #run ordinary();
main :: () {}
",
    )
    .unwrap();
    let (findings, text) = lint(
        &path,
        &[
            ("redundant_alias", Level::Warn),
            ("unused_variable", Level::Warn),
        ],
    );

    assert_eq!(findings.len(), 2, "{}", rendered(&findings, &text, &path));
    assert!(findings.iter().any(|f| f.rule == "redundant_alias"));
    assert!(findings.iter().any(|f| f.rule == "unused_variable"));
}

#[test]
fn nested_procedures_in_run_and_insert_operands_keep_their_boundaries() {
    for definition in [
        "VALUE :: #run -> int { unused_local := 0; answer := 11; return answer; };",
        "#insert -> string { unused_local := 0; answer := \"\"; return answer; };",
    ] {
        let root = TempDir::new("style-code-operand-body");
        let path = root.join("main.jai");

        std::fs::write(&path, format!("{definition}\nmain :: () {{}}\n")).unwrap();
        let (findings, text) = lint(
            &path,
            &[
                ("redundant_alias", Level::Warn),
                ("unused_variable", Level::Warn),
            ],
        );

        assert!(findings.is_empty(), "{}", rendered(&findings, &text, &path));
    }
}

#[test]
fn context_spelling_leaves_a_declared_context_and_unchecked_code_alone() {
    for name in ["declared.jai", "unchecked.jai"] {
        let path = repo().join("tests/lint/context_spelling").join(name);
        let (lints, text) = lint(&path, &[("context_spelling", Level::Warn)]);

        assert!(lints.is_empty(), "{}", rendered(&lints, &text, &path));
    }
}

#[test]
fn unused_variable_runs_on_the_statements_before_a_failure() {
    // The body does not compile, yet what is declared before the failure is judged.
    let dir = TempDir::new("jailint-failed-body");
    let path = dir.join("failed.jai");

    std::fs::write(
        &path,
        "#import \"Basic\";\n\
         broken :: () {\n\
         \x20   unused := 5;\n\
         \x20   used_later := 1;\n\
         \x20   used_in_failure := 2;\n\
         \x20   nothing_called_this(used_in_failure);\n\
         \x20   print(\"%\\n\", used_later);\n\
         }\n\
         main :: () { broken(); }\n",
    )
    .unwrap();

    let (lints, text) = lint_failing(&path, &[("unused_variable", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert_eq!(&text[lints[0].start..lints[0].end], "unused");
}

#[test]
fn typed_rules_run_on_the_statements_before_a_failure() {
    // `identity_op` reads types the compiler recorded: those before the failure are whole,
    // and the statement after it, whose type was never found, is left alone.
    let dir = TempDir::new("jailint-failed-typed");
    let path = dir.join("failed.jai");

    std::fs::write(
        &path,
        "broken :: (n: s32) -> s32 {\n\
         \x20   m := n + 0;\n\
         \x20   nothing_called_this(m);\n\
         \x20   k := unknown_value * 1;\n\
         \x20   return m;\n\
         }\n\
         main :: () { broken(1); }\n",
    )
    .unwrap();

    let (lints, text) = lint_failing(&path, &[("identity_op", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert_eq!(&text[lints[0].start..lints[0].end], "n + 0");
}

#[test]
fn unused_variable_leaves_a_declaration_that_failed_to_check_alone() {
    // `bad` has no value the compiler could check, so the error is what to fix first; `fine` is
    // unused for certain.
    let dir = TempDir::new("jailint-failed-declaration");
    let path = dir.join("failed.jai");

    std::fs::write(
        &path,
        "#import \"Basic\";\n\
         broken :: () {\n\
         \x20   bad: int = \"text\";\n\
         \x20   fine := 1;\n\
         }\n\
         main :: () { broken(); }\n",
    )
    .unwrap();

    let (lints, text) = lint_failing(&path, &[("unused_variable", Level::Warn)]);

    assert_eq!(lints.len(), 1, "{}", rendered(&lints, &text, &path));
    assert_eq!(&text[lints[0].start..lints[0].end], "fine");
}

#[test]
fn lifetime_a_stored_argument_is_not_freed_with_the_storage_it_is_stored_in() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/stored-argument-frees.jai");
    let (lints, text) = lint(
        &path,
        &[
            ("double_free", Level::Warn),
            ("use_after_free", Level::Warn),
        ],
    );
    let first_real = text.find("freed_by_the_callee ::").unwrap();

    assert_eq!(lints.len(), 2, "{}", rendered(&lints, &text, &path));
    assert!(
        lints.iter().all(|l| l.start > first_real),
        "{}",
        rendered(&lints, &text, &path)
    );
}

#[test]
fn lifetime_loop_elements_are_new_on_every_run() {
    let path = repo().join("tests/lint/pointer_lifetime/strict/loop-elements.jai");
    let lint = |mode| {
        lint_with(
            &path,
            &[
                ("use_after_free", Level::Warn),
                ("double_free", Level::Warn),
            ],
            Config {
                lifetime_mode: mode,
                ..Config::default()
            },
        )
    };
    let (lints, text) = lint(Some(jacket_config::LifetimeMode::Strict));
    let (by_default, _) = lint(None);
    let bad = text.find("bad_twice_in_one_run ::").unwrap();

    for lints in [&lints, &by_default] {
        assert!(
            lints.iter().all(|l| l.start > bad),
            "{}",
            rendered(lints, &text, &path)
        );
    }

    for name in [
        "bad_twice_in_one_run ::",
        "bad_same_pointer_every_run ::",
        "bad_kept_from_an_earlier_run ::",
        "bad_copy_and_element ::",
        "bad_same_subscript_every_run ::",
        "bad_twice_under_a_moving_subscript ::",
        "bad_element_twice ::",
    ] {
        let from = text.find(name).unwrap();
        let to = text[from..].find("\n}\n").unwrap() + from;

        assert!(
            lints.iter().any(|l| l.start > from && l.start < to),
            "{name} not reported:\n{}",
            rendered(&lints, &text, &path)
        );
    }
}

#[test]
fn a_deferred_free_of_a_returned_value_is_reported_once() {
    let path = repo().join("tests/lint/defer_frees_returned/both-rules.jai");
    let both = [
        ("defer_frees_returned", Level::Deny),
        ("use_after_free", Level::Deny),
    ];
    let reported = |levels: &[(&str, Level)]| {
        let (lints, _) = lint(&path, levels);

        lints.iter().map(|l| l.rule).collect::<Vec<_>>()
    };

    assert_eq!(reported(&both), ["defer_frees_returned"; 2]);
    assert_eq!(reported(&both[1..]), ["use_after_free"; 2]);
    // A lower level does not stand in for a higher one: the run must still fail.
    assert_eq!(
        reported(&[
            ("defer_frees_returned", Level::Warn),
            ("use_after_free", Level::Deny),
        ]),
        [
            "defer_frees_returned",
            "use_after_free",
            "defer_frees_returned",
            "use_after_free"
        ]
    );
}

#[test]
fn a_suppression_in_a_block_comment_is_reported() {
    let path = repo().join("tests/lint/unknown_allow/bad.jai");
    let (lints, _) = lint(&path, &[("unknown_allow", Level::Warn)]);

    assert_eq!(
        lints
            .iter()
            .filter(|l| l.message.contains("block comment"))
            .count(),
        2
    );
}
