//! `jai-language-server`'s integration tests, built as one binary so the compiler is linked once.
//! Every file in this folder is a module here, its own `[[test]]` in `Cargo.toml`, or a
//! support module another file declares; `every_test_file_is_built` fails otherwise.

#[path = "alias_navigation.rs"]
mod alias_navigation;
#[path = "alternate_targets_memory.rs"]
mod alternate_targets_memory;
#[path = "aside_after_change.rs"]
mod aside_after_change;
#[path = "auto_import.rs"]
mod auto_import;
#[path = "auto_import_cold_index.rs"]
mod auto_import_cold_index;
#[path = "bad_import_argument_edit.rs"]
mod bad_import_argument_edit;
#[path = "baked_default_names.rs"]
mod baked_default_names;
#[path = "bare_enum_members.rs"]
mod bare_enum_members;
#[path = "bare_polymorph_after_edit.rs"]
mod bare_polymorph_after_edit;
#[path = "bodiless_parameters.rs"]
mod bodiless_parameters;
#[path = "body_edit_in_built_program.rs"]
mod body_edit_in_built_program;
#[path = "build_exits_on_failure.rs"]
mod build_exits_on_failure;
#[path = "build_facts.rs"]
mod build_facts;
#[path = "build_file_entries.rs"]
mod build_file_entries;
#[path = "build_metaprograms.rs"]
mod build_metaprograms;
#[path = "build_report_recovery.rs"]
mod build_report_recovery;
#[path = "build_script_exit.rs"]
mod build_script_exit;
#[path = "cached_declaration_edit.rs"]
mod cached_declaration_edit;
#[path = "call_mismatch_anchor.rs"]
mod call_mismatch_anchor;
#[path = "call_snippets.rs"]
mod call_snippets;
#[path = "callback_arguments.rs"]
mod callback_arguments;
#[path = "client_replays.rs"]
mod client_replays;
mod closed_output;

#[path = "compile_reuse.rs"]
mod compile_reuse;
#[path = "compile_time_budget.rs"]
mod compile_time_budget;
#[path = "compile_time_faults.rs"]
mod compile_time_faults;
#[path = "compile_time_lints.rs"]
mod compile_time_lints;
#[path = "compile_time_services.rs"]
mod compile_time_services;
#[path = "compiler_report_diagnostics.rs"]
mod compiler_report_diagnostics;
#[path = "completion_expected_type.rs"]
mod completion_expected_type;
#[path = "completion_member_paths.rs"]
mod completion_member_paths;
#[path = "completion_pending_compile.rs"]
mod completion_pending_compile;
#[path = "completion_receivers.rs"]
mod completion_receivers;
#[path = "completion_struct_literal.rs"]
mod completion_struct_literal;
#[path = "compound_assignment.rs"]
mod compound_assignment;
#[path = "declaration_edit_beside_failures.rs"]
mod declaration_edit_beside_failures;
#[path = "declaration_edit_drops_use.rs"]
mod declaration_edit_drops_use;
#[path = "declaration_edit_duplicates.rs"]
mod declaration_edit_duplicates;
#[path = "declaration_edit_hovers.rs"]
mod declaration_edit_hovers;
#[path = "declaration_edit_in_built_program.rs"]
mod declaration_edit_in_built_program;
#[path = "declaration_edit_in_place.rs"]
mod declaration_edit_in_place;
mod declaration_edit_struct_instances;
#[path = "declaration_edit_syntax.rs"]
mod declaration_edit_syntax;
#[path = "declaration_implementation.rs"]
mod declaration_implementation;
#[path = "decorations_on_workers.rs"]
mod decorations_on_workers;
#[path = "deferred_library_bodies.rs"]
mod deferred_library_bodies;
#[path = "definition_generated.rs"]
mod definition_generated;
#[path = "deprecated.rs"]
mod deprecated;
#[path = "diagnostics.rs"]
mod diagnostics;
#[path = "diagnostics_await_build.rs"]
mod diagnostics_await_build;
#[path = "differential.rs"]
mod differential;
#[path = "doc_comments.rs"]
mod doc_comments;
mod early_body_checks_in_build;
#[path = "edit_corpus.rs"]
mod edit_corpus;
#[path = "edit_never_returns.rs"]
mod edit_never_returns;
#[path = "edit_use_of_polymorph.rs"]
mod edit_use_of_polymorph;
#[path = "edited_errors.rs"]
mod edited_errors;
#[path = "edited_matches_fresh.rs"]
mod edited_matches_fresh;
#[path = "editor_audit.rs"]
mod editor_audit;
#[path = "editor_mode_waits.rs"]
mod editor_mode_waits;
#[path = "entry_probes.rs"]
mod entry_probes;
#[path = "entry_traversals.rs"]
mod entry_traversals;
#[path = "enum_dot_completion.rs"]
mod enum_dot_completion;
#[path = "enum_dot_protocol.rs"]
mod enum_dot_protocol;
#[path = "enum_using.rs"]
mod enum_using;
#[path = "failed_body_in_build.rs"]
mod failed_body_in_build;
#[path = "features.rs"]
mod features;
#[path = "file_uris.rs"]
mod file_uris;
#[path = "fix_all_after_publication.rs"]
mod fix_all_after_publication;
#[path = "for_expansion_names.rs"]
mod for_expansion_names;
#[path = "formatting.rs"]
mod formatting;
#[path = "framing.rs"]
mod framing;
#[path = "fuzz_regressions.rs"]
mod fuzz_regressions;
#[path = "generated_code.rs"]
mod generated_code;
#[path = "generated_fields.rs"]
mod generated_fields;
#[path = "generic_descriptor_hover.rs"]
mod generic_descriptor_hover;
#[path = "hierarchy.rs"]
mod hierarchy;
#[path = "hints_through_edits.rs"]
mod hints_through_edits;
#[path = "hover_baked_parameters.rs"]
mod hover_baked_parameters;
#[path = "hover_directive_operands.rs"]
mod hover_directive_operands;
#[path = "hover_generic_fields.rs"]
mod hover_generic_fields;
#[path = "hover_modify.rs"]
mod hover_modify;
#[path = "hover_multiline_headers.rs"]
mod hover_multiline_headers;
#[path = "hover_procedure_arguments.rs"]
mod hover_procedure_arguments;
#[path = "hover_source_only.rs"]
mod hover_source_only;
#[path = "hover_wrapped_signature.rs"]
mod hover_wrapped_signature;
#[path = "ide_audit_regressions.rs"]
mod ide_audit_regressions;
#[path = "import_discovery.rs"]
mod import_discovery;
#[path = "import_path_agreement.rs"]
mod import_path_agreement;
#[path = "import_paths.rs"]
mod import_paths;
#[path = "support/in_place.rs"]
mod in_place;
#[path = "inactive_arm_hover.rs"]
mod inactive_arm_hover;
#[path = "incremental_fresh.rs"]
mod incremental_fresh;
#[path = "indexing_choice.rs"]
mod indexing_choice;
#[path = "indexing_progress.rs"]
mod indexing_progress;
#[path = "indexing_retained.rs"]
mod indexing_retained;
#[path = "inserted_backtick_declarations.rs"]
mod inserted_backtick_declarations;
#[path = "interpolates.rs"]
mod interpolates;
#[path = "item_reads.rs"]
mod item_reads;
#[path = "jacket_toml.rs"]
mod jacket_toml;
#[path = "kept_decorations.rs"]
mod kept_decorations;
#[path = "late_manifest.rs"]
mod late_manifest;
#[path = "late_type_table.rs"]
mod late_type_table;
#[path = "lent_for_lints.rs"]
mod lent_for_lints;
#[path = "linked_editing.rs"]
mod linked_editing;
#[path = "links.rs"]
mod links;
#[path = "lints_beside_errors.rs"]
mod lints_beside_errors;
#[path = "loaded_fragments.rs"]
mod loaded_fragments;
#[path = "long_polymorph_names.rs"]
mod long_polymorph_names;
#[path = "macro_overflow_hang.rs"]
mod macro_overflow_hang;
#[path = "mapped_import_names.rs"]
mod mapped_import_names;
#[path = "member_completion_receivers.rs"]
mod member_completion_receivers;
#[path = "members.rs"]
mod members;
#[path = "module_alias_uses.rs"]
mod module_alias_uses;
#[path = "module_programs.rs"]
mod module_programs;
#[path = "module_roots.rs"]
mod module_roots;
#[path = "modules.rs"]
mod modules;
#[path = "multi_entry_hover.rs"]
mod multi_entry_hover;
#[path = "named_arguments.rs"]
mod named_arguments;
#[path = "navigation_associations.rs"]
mod navigation_associations;
#[path = "no_compile_in_requests.rs"]
mod no_compile_in_requests;
#[path = "note_readers.rs"]
mod note_readers;
#[path = "note_readers_deferred.rs"]
mod note_readers_deferred;
#[path = "operator_on_unknown_operand.rs"]
mod operator_on_unknown_operand;
#[path = "outer_name_after_edit.rs"]
mod outer_name_after_edit;
#[path = "outline.rs"]
mod outline;
#[path = "package_versions.rs"]
mod package_versions;
#[path = "parameter_name_hints.rs"]
mod parameter_name_hints;
#[path = "parked_pull_after_parse.rs"]
mod parked_pull_after_parse;
#[path = "parse_on_thread.rs"]
mod parse_on_thread;
#[path = "partial_edits.rs"]
mod partial_edits;
#[path = "poly_hints.rs"]
mod poly_hints;
#[path = "poly_interface_receivers.rs"]
mod poly_interface_receivers;
#[path = "poly_struct_constants.rs"]
mod poly_struct_constants;
#[path = "polymorph_instances.rs"]
mod polymorph_instances;
#[path = "polymorph_summary_retry.rs"]
mod polymorph_summary_retry;
#[path = "polymorph_type_argument.rs"]
mod polymorph_type_argument;
#[path = "prelude_entry.rs"]
mod prelude_entry;
#[path = "print_like.rs"]
mod print_like;
#[path = "program_status.rs"]
mod program_status;
#[path = "project_graph_changes.rs"]
mod project_graph_changes;
#[path = "project_graph_indexed.rs"]
mod project_graph_indexed;
#[path = "protocol.rs"]
mod protocol;
#[path = "protocol_robustness.rs"]
mod protocol_robustness;
#[path = "pull_load_walks.rs"]
mod pull_load_walks;
#[path = "qualified_values.rs"]
mod qualified_values;
#[path = "quick_fix_after_undo.rs"]
mod quick_fix_after_undo;
#[path = "quick_fix_edit_ranges.rs"]
mod quick_fix_edit_ranges;
#[path = "quick_fixes.rs"]
mod quick_fixes;
#[path = "quoted_code_probes.rs"]
mod quoted_code_probes;
#[path = "range_length.rs"]
mod range_length;
#[path = "reach_scans.rs"]
mod reach_scans;
#[path = "reexport_navigation.rs"]
mod reexport_navigation;
#[path = "refactor.rs"]
mod refactor;
#[path = "refresh_after_check.rs"]
mod refresh_after_check;
#[path = "refresh_coalescing.rs"]
mod refresh_coalescing;
#[path = "refused_declaration_edit.rs"]
mod refused_declaration_edit;
#[path = "reindex_scope.rs"]
mod reindex_scope;
#[path = "related_documents.rs"]
mod related_documents;
#[path = "rename.rs"]
mod rename;
#[path = "rename_capture.rs"]
mod rename_capture;
#[path = "reopened_buffer.rs"]
mod reopened_buffer;
#[path = "replaced_declaration_segment.rs"]
mod replaced_declaration_segment;
#[path = "replay.rs"]
mod replay;
#[path = "resilience.rs"]
mod resilience;
#[path = "retired_instance.rs"]
mod retired_instance;
#[path = "run_hints.rs"]
mod run_hints;
#[path = "run_lenses.rs"]
mod run_lenses;
#[path = "run_path_diagnostics.rs"]
mod run_path_diagnostics;
#[path = "run_processes.rs"]
mod run_processes;
#[path = "sandbox_unavailable.rs"]
mod sandbox_unavailable;
#[path = "saved_configuration.rs"]
mod saved_configuration;
#[path = "scope_diagnostics.rs"]
mod scope_diagnostics;
#[path = "scope_directive.rs"]
mod scope_directive;
#[path = "scope_values.rs"]
mod scope_values;
#[path = "semantic.rs"]
mod semantic;
#[path = "semantic_context.rs"]
mod semantic_context;
#[path = "semantic_tokens_ranges.rs"]
mod semantic_tokens_ranges;
#[path = "session_logs.rs"]
mod session_logs;
#[path = "silent_disk_edit.rs"]
mod silent_disk_edit;
#[path = "sketch_asm.rs"]
mod sketch_asm;
#[path = "sketch_parameters.rs"]
mod sketch_parameters;
#[path = "snippet_actions.rs"]
mod snippet_actions;
#[path = "source.rs"]
mod source;
#[path = "stallable_build_edits.rs"]
mod stallable_build_edits;
#[path = "stdio.rs"]
mod stdio;
#[path = "stdio_code_lenses.rs"]
mod stdio_code_lenses;
#[path = "stdio_completion_fields.rs"]
mod stdio_completion_fields;
#[path = "stdio_indexing_idle.rs"]
mod stdio_indexing_idle;
#[path = "stdio_indexing_progress.rs"]
mod stdio_indexing_progress;
#[path = "stdio_pull_after_edit.rs"]
mod stdio_pull_after_edit;
#[path = "stdio_undo_clears_error.rs"]
mod stdio_undo_clears_error;
#[path = "suggestion_actions.rs"]
mod suggestion_actions;
#[path = "test_lenses.rs"]
mod test_lenses;
#[path = "tests_count_as_used.rs"]
mod tests_count_as_used;
#[path = "text_work.rs"]
mod text_work;
#[path = "token_splice.rs"]
mod token_splice;
#[path = "trait_this_hang.rs"]
mod trait_this_hang;
#[path = "type_hierarchy.rs"]
mod type_hierarchy;
#[path = "../examples/support/typing_files.rs"]
mod typing_files;
#[path = "typing_regressions.rs"]
mod typing_regressions;
#[path = "typing_session.rs"]
mod typing_session;
#[path = "unanswered_progress_token.rs"]
mod unanswered_progress_token;
#[path = "unreachable.rs"]
mod unreachable;
#[path = "unsaved_dependency_revert.rs"]
mod unsaved_dependency_revert;
#[path = "update_notice.rs"]
mod update_notice;
#[path = "using_filters.rs"]
mod using_filters;
#[path = "watch_registration.rs"]
mod watch_registration;
#[path = "worker_panic.rs"]
mod worker_panic;
#[path = "../examples/support/workspace_session.rs"]
#[allow(dead_code)]
mod workspace_checker;
#[path = "workspace_scan_on_thread.rs"]
mod workspace_scan_on_thread;
#[path = "workspace_session.rs"]
mod workspace_session;
#[path = "workspace_trust.rs"]
mod workspace_trust;

/// The interrupt state is process-wide, so a test that sets it must not share this binary's
/// threads with the rest: they live in `interrupts.rs`.
#[test]
fn no_test_here_touches_the_process_wide_interrupt_state() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let main = std::fs::read_to_string(dir.join("main.rs")).unwrap();
    let offenders: Vec<_> = main
        .lines()
        .filter_map(|line| line.trim().strip_prefix("#[path = \""))
        .filter_map(|rest| rest.strip_suffix("\"]"))
        .filter(|file| {
            std::fs::read_to_string(dir.join(file))
                .unwrap()
                .contains("interrupt::")
        })
        .collect();

    assert!(
        offenders.is_empty(),
        "move these to interrupts.rs: {offenders:?}"
    );
}

#[test]
fn every_test_file_is_built() {
    test_support::layout::assert_every_test_file_is_built(env!("CARGO_MANIFEST_DIR"));
}
