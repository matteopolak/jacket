//! `jaic`'s integration tests, built as one binary so the compiler is linked once.
//! Every file in this folder is a module here, its own `[[test]]` in `Cargo.toml`, or a
//! support module another file declares; `every_test_file_is_built` fails otherwise.
//!
//! Ours: Jacket's own tooling and the compiler/library contract

#[path = "aggregate_dependencies.rs"]
mod aggregate_dependencies;
#[path = "ambiguous_imported_types.rs"]
mod ambiguous_imported_types;
#[path = "asm_diagnostics.rs"]
mod asm_diagnostics;
#[path = "asm_syscall_sandbox.rs"]
mod asm_syscall_sandbox;
#[path = "assignment_count.rs"]
mod assignment_count;
#[path = "atomic_permissions.rs"]
mod atomic_permissions;
#[path = "atomics.rs"]
mod atomics;
#[path = "bake_overloads.rs"]
mod bake_overloads;
#[path = "bake_partial.rs"]
mod bake_partial;
#[path = "black_box.rs"]
mod black_box;
#[path = "body_waits.rs"]
mod body_waits;
#[path = "broken_signature_arguments.rs"]
mod broken_signature_arguments;
#[path = "call_declaration_hints.rs"]
mod call_declaration_hints;
#[path = "call_diagnostic_codes.rs"]
mod call_diagnostic_codes;
#[path = "call_diagnostics.rs"]
mod call_diagnostics;
#[path = "callable_provenance.rs"]
mod callable_provenance;
#[path = "cast_semantics.rs"]
mod cast_semantics;
#[path = "cast_shifts.rs"]
mod cast_shifts;
#[path = "char_literal_types.rs"]
mod char_literal_types;
#[path = "check_only_output.rs"]
mod check_only_output;
#[path = "checked_operand_types.rs"]
mod checked_operand_types;
#[path = "cleanroom_variable_constness.rs"]
mod cleanroom_variable_constness;
#[path = "code_flags.rs"]
mod code_flags;
#[path = "code_parameters.rs"]
mod code_parameters;
#[path = "compile_time_only_code.rs"]
mod compile_time_only_code;
#[path = "compile_time_threads.rs"]
mod compile_time_threads;
#[path = "constant_parameter_types.rs"]
mod constant_parameter_types;
#[path = "consteval_diagnostics.rs"]
mod consteval_diagnostics;
#[path = "context.rs"]
mod context;
#[path = "conversion_hints.rs"]
mod conversion_hints;
#[path = "corpus.rs"]
mod corpus;
#[path = "debug_type_names.rs"]
mod debug_type_names;
#[path = "debug_types_of_unlaid_structs.rs"]
mod debug_types_of_unlaid_structs;
#[path = "declaration_edits.rs"]
mod declaration_edits;
#[path = "declaration_notes.rs"]
mod declaration_notes;
#[path = "default_type.rs"]
mod default_type;
#[path = "deferred_imports.rs"]
mod deferred_imports;
#[path = "deprecations.rs"]
mod deprecations;
#[path = "diagnostic_messages_sema.rs"]
mod diagnostic_messages_sema;
#[path = "diagnostic_messages_syntax.rs"]
mod diagnostic_messages_syntax;
#[path = "enum_dependencies.rs"]
mod enum_dependencies;
#[path = "evaluation_budgets.rs"]
mod evaluation_budgets;
#[path = "expansion_phases.rs"]
mod expansion_phases;
#[path = "expected_programs.rs"]
mod expected_programs;
#[path = "file_index.rs"]
mod file_index;
#[path = "foreign_c_library.rs"]
mod foreign_c_library;
#[path = "foreign_call_plans.rs"]
mod foreign_call_plans;
#[path = "formatter_lexer.rs"]
mod formatter_lexer;
#[path = "freed_heap.rs"]
mod freed_heap;
#[path = "freestanding_runtime.rs"]
mod freestanding_runtime;
#[path = "frozen_determinism.rs"]
mod frozen_determinism;
#[path = "generic_pointers.rs"]
mod generic_pointers;
#[path = "getrect_clipboard_dependency.rs"]
mod getrect_clipboard_dependency;
#[path = "hex_float_literals.rs"]
mod hex_float_literals;
#[path = "high_bit_constants.rs"]
mod high_bit_constants;
#[path = "host_long_double.rs"]
mod host_long_double;
#[path = "host_runs.rs"]
mod host_runs;
#[path = "host_target.rs"]
mod host_target;
#[path = "ide_alias_names.rs"]
mod ide_alias_names;
#[path = "ide_backtick_insert_scope.rs"]
mod ide_backtick_insert_scope;
#[path = "ide_deadline.rs"]
mod ide_deadline;
#[path = "ide_entry.rs"]
mod ide_entry;
#[path = "ide_facts_golden.rs"]
mod ide_facts_golden;
#[path = "ide_failed_resolution.rs"]
mod ide_failed_resolution;
#[path = "ide_kept_source.rs"]
mod ide_kept_source;
#[path = "ide_layout.rs"]
mod ide_layout;
#[path = "ide_lifetimes.rs"]
mod ide_lifetimes;
#[path = "ide_local_scopes.rs"]
mod ide_local_scopes;
#[path = "ide_operator_member_references.rs"]
mod ide_operator_member_references;
#[path = "ide_operator_operands.rs"]
mod ide_operator_operands;
#[path = "ide_retried_body.rs"]
mod ide_retried_body;
#[path = "ide_span_index.rs"]
mod ide_span_index;
#[path = "ifx_callable_headers.rs"]
mod ifx_callable_headers;
#[path = "import_groups.rs"]
mod import_groups;
#[path = "insert_backtick_names.rs"]
mod insert_backtick_names;
#[path = "insert_scope.rs"]
mod insert_scope;
#[path = "insert_site.rs"]
mod insert_site;
#[path = "inserted_float_locals.rs"]
mod inserted_float_locals;
#[path = "integer_constant_arithmetic.rs"]
mod integer_constant_arithmetic;
#[path = "integer_to_float.rs"]
mod integer_to_float;
#[path = "interception.rs"]
mod interception;
#[path = "interfaces.rs"]
mod interfaces;
#[path = "interp_division.rs"]
mod interp_division;
#[path = "interp_fused_ops.rs"]
mod interp_fused_ops;
#[path = "interp_inline.rs"]
mod interp_inline;
#[path = "interp_lanes.rs"]
mod interp_lanes;
#[path = "interp_native_frame.rs"]
mod interp_native_frame;
#[path = "interp_shared_registers.rs"]
mod interp_shared_registers;
#[path = "interp_stack_trace.rs"]
mod interp_stack_trace;
#[path = "interpolates.rs"]
mod interpolates;
#[path = "interpreter_hook.rs"]
mod interpreter_hook;
#[path = "ir_sink.rs"]
mod ir_sink;
#[path = "keyword_declarations.rs"]
mod keyword_declarations;
#[path = "lang_items.rs"]
mod lang_items;
#[path = "large_overload_sets.rs"]
mod large_overload_sets;
#[path = "layout.rs"]
mod layout;
#[path = "lexer_target_tags.rs"]
mod lexer_target_tags;
#[path = "lexicon_json.rs"]
mod lexicon_json;
#[path = "libc_stand_in_bounds.rs"]
mod libc_stand_in_bounds;
#[path = "library_bodies.rs"]
mod library_bodies;
#[path = "library_layout_asserts.rs"]
mod library_layout_asserts;
#[path = "library_phases.rs"]
mod library_phases;
#[path = "literals.rs"]
mod literals;
#[path = "loaded_import_scope.rs"]
mod loaded_import_scope;
#[path = "local_constant_order.rs"]
mod local_constant_order;
#[path = "machine_intrinsics.rs"]
mod machine_intrinsics;
#[path = "meaning_gate.rs"]
mod meaning_gate;
#[path = "meaning_variants.rs"]
mod meaning_variants;
#[path = "meta_op_names.rs"]
mod meta_op_names;
#[path = "metaprogram_reports.rs"]
mod metaprogram_reports;
#[path = "mixed_comparisons.rs"]
mod mixed_comparisons;
#[path = "modify_answers.rs"]
mod modify_answers;
#[path = "module_parameter_defaults.rs"]
mod module_parameter_defaults;
#[path = "module_parameter_enums.rs"]
mod module_parameter_enums;
#[path = "module_private_names.rs"]
mod module_private_names;
#[path = "module_this.rs"]
mod module_this;
#[path = "module_written_defaults.rs"]
mod module_written_defaults;
#[path = "modules.rs"]
mod modules;
#[path = "name_resolution.rs"]
mod name_resolution;
#[path = "named_while.rs"]
mod named_while;
#[path = "narrow_filters.rs"]
mod narrow_filters;
#[path = "native_check_hook.rs"]
mod native_check_hook;
#[path = "never_returns.rs"]
mod never_returns;
#[path = "nominal_comparisons.rs"]
mod nominal_comparisons;
#[path = "null_parameter_default.rs"]
mod null_parameter_default;
#[path = "older_spellings.rs"]
mod older_spellings;
#[path = "operator_filters.rs"]
mod operator_filters;
#[path = "operator_home_module.rs"]
mod operator_home_module;
#[path = "operator_literal_operands.rs"]
mod operator_literal_operands;
#[path = "operator_visibility.rs"]
mod operator_visibility;
#[path = "overload_code_literals.rs"]
mod overload_code_literals;
#[path = "overload_constant_arguments.rs"]
mod overload_constant_arguments;
#[path = "overload_defaults.rs"]
mod overload_defaults;
#[path = "overload_exact_match.rs"]
mod overload_exact_match;
#[path = "overload_integer_constants.rs"]
mod overload_integer_constants;
#[path = "overload_literal_fit.rs"]
mod overload_literal_fit;
#[path = "overload_near_misses.rs"]
mod overload_near_misses;
#[path = "overload_work.rs"]
mod overload_work;
#[path = "parser_hints.rs"]
mod parser_hints;
#[path = "pending_expansion.rs"]
mod pending_expansion;
#[path = "placed_literal_members.rs"]
mod placed_literal_members;
#[path = "placeholder_dependencies.rs"]
mod placeholder_dependencies;
#[path = "pointer_subscript.rs"]
mod pointer_subscript;
#[path = "poly_body_note.rs"]
mod poly_body_note;
#[path = "poly_default_check.rs"]
mod poly_default_check;
#[path = "poly_inference_errors.rs"]
mod poly_inference_errors;
#[path = "poly_proc_type_struct_argument.rs"]
mod poly_proc_type_struct_argument;
#[path = "poly_tracking.rs"]
mod poly_tracking;
#[path = "polymorph_hints.rs"]
mod polymorph_hints;
#[path = "polymorphic_type_values.rs"]
mod polymorphic_type_values;
#[path = "prelude_entry.rs"]
mod prelude_entry;
#[path = "procedure_type_defaults.rs"]
mod procedure_type_defaults;
#[path = "program_file_checks.rs"]
mod program_file_checks;
#[path = "program_parameter_origin.rs"]
mod program_parameter_origin;
#[path = "pthread_names.rs"]
mod pthread_names;
#[path = "raw_pointers.rs"]
mod raw_pointers;
#[path = "readiness_preservation.rs"]
mod readiness_preservation;
#[path = "recursive_code.rs"]
mod recursive_code;
#[path = "recursive_variadic_struct.rs"]
mod recursive_variadic_struct;
#[path = "reflection.rs"]
mod reflection;
#[path = "rejected_constructs.rs"]
mod rejected_constructs;
#[path = "rejected_forms.rs"]
mod rejected_forms;
#[path = "return_in_defer.rs"]
mod return_in_defer;
#[path = "run_result_constants.rs"]
mod run_result_constants;
#[path = "runtime_config.rs"]
mod runtime_config;
#[path = "runtime_contract.rs"]
mod runtime_contract;
#[path = "same_name_types.rs"]
mod same_name_types;
#[path = "same_named_types.rs"]
mod same_named_types;
#[path = "sema_version_drift.rs"]
mod sema_version_drift;
#[path = "soft_x87_edges.rs"]
mod soft_x87_edges;
#[path = "stdlib_index_epoch.rs"]
mod stdlib_index_epoch;
#[path = "storage_aliases.rs"]
mod storage_aliases;
#[path = "struct_arguments.rs"]
mod struct_arguments;
#[path = "struct_default_overrides.rs"]
mod struct_default_overrides;
#[path = "struct_diagnostics.rs"]
mod struct_diagnostics;
#[path = "struct_field_fastpath.rs"]
mod struct_field_fastpath;
#[path = "struct_keyword_hint.rs"]
mod struct_keyword_hint;
#[path = "struct_using_module.rs"]
mod struct_using_module;
#[path = "symmetric_procedures.rs"]
mod symmetric_procedures;
#[path = "target_architecture.rs"]
mod target_architecture;
#[path = "temporary_escapes.rs"]
mod temporary_escapes;
#[path = "thread_entry_abi.rs"]
mod thread_entry_abi;
#[path = "toolchain_policy.rs"]
mod toolchain_policy;
#[path = "type_key_memo.rs"]
mod type_key_memo;
#[path = "typed_builtin_keys.rs"]
mod typed_builtin_keys;
#[path = "typed_nodes.rs"]
mod typed_nodes;
#[path = "typed_program_config.rs"]
mod typed_program_config;
#[path = "unit_test_policy.rs"]
mod unit_test_policy;
#[path = "unsigned_negation.rs"]
mod unsigned_negation;
#[path = "unused_struct_defaults.rs"]
mod unused_struct_defaults;
#[path = "using_clash_spans.rs"]
mod using_clash_spans;
#[path = "using_needs_members.rs"]
mod using_needs_members;
#[path = "using_parameter_writes.rs"]
mod using_parameter_writes;
#[path = "using_redeclaration.rs"]
mod using_redeclaration;
#[path = "variadics.rs"]
mod variadics;
#[path = "void_ifx.rs"]
mod void_ifx;
#[path = "warning_hints.rs"]
mod warning_hints;
#[path = "wide_scalars.rs"]
mod wide_scalars;
#[path = "windows_cross_files.rs"]
mod windows_cross_files;
#[path = "windows_imports.rs"]
mod windows_imports;
#[path = "windows_threads.rs"]
mod windows_threads;
#[path = "workspaces_released.rs"]
mod workspaces_released;

#[test]
fn every_test_file_is_built() {
    test_support::layout::assert_every_test_file_is_built(env!("CARGO_MANIFEST_DIR"));
}

#[path = "ir_codec.rs"]
mod ir_codec;
#[path = "negated_literals.rs"]
mod negated_literals;
#[path = "number_tables.rs"]
mod number_tables;
#[path = "table_memory.rs"]
mod table_memory;
#[path = "unit_bodies.rs"]
mod unit_bodies;
#[path = "unit_disk.rs"]
mod unit_disk;
#[path = "unit_import.rs"]
mod unit_import;
#[path = "unit_memory.rs"]
mod unit_memory;
#[path = "unit_roundtrip.rs"]
mod unit_roundtrip;

#[path = "unit_gaps.rs"]
mod unit_gaps;
#[path = "unit_runs.rs"]
mod unit_runs;
