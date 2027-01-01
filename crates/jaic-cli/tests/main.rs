//! `jaic-cli`'s integration tests, built as one binary so the compiler is linked once.
//! Every file in this folder is a module here, its own `[[test]]` in `Cargo.toml`, or a
//! support module another file declares; `every_test_file_is_built` fails otherwise.

#[path = "arena_commit.rs"]
mod arena_commit;
#[path = "argument_order.rs"]
mod argument_order;
#[path = "asm_syscall.rs"]
mod asm_syscall;
#[path = "avr.rs"]
mod avr;
#[path = "body_allocations.rs"]
mod body_allocations;
#[path = "body_cache.rs"]
mod body_cache;
#[path = "browser_guard.rs"]
mod browser_guard;
#[path = "build_file_interp.rs"]
mod build_file_interp;
#[path = "build_profile.rs"]
mod build_profile;
#[path = "build_status.rs"]
mod build_status;
#[path = "build_strings.rs"]
mod build_strings;
#[path = "c_call_extension.rs"]
mod c_call_extension;
#[path = "cache_edits.rs"]
mod cache_edits;
#[path = "cache_order.rs"]
mod cache_order;
#[path = "cache_reports.rs"]
mod cache_reports;
#[path = "cache_stats.rs"]
mod cache_stats;
#[path = "cached_constants.rs"]
mod cached_constants;
#[path = "callable_provenance.rs"]
mod callable_provenance;
#[path = "cli.rs"]
mod cli;
mod closed_output;

#[path = "code_nodes_after_output.rs"]
mod code_nodes_after_output;
#[path = "code_roundtrips.rs"]
mod code_roundtrips;
#[path = "command_app.rs"]
mod command_app;
#[path = "compile_time_services.rs"]
mod compile_time_services;
#[path = "compiler_catalogue.rs"]
mod compiler_catalogue;
#[path = "compiler_primitives.rs"]
mod compiler_primitives;
#[path = "cross_file_calls.rs"]
mod cross_file_calls;
#[path = "cross_roots.rs"]
mod cross_roots;
#[path = "cross_run_scaling.rs"]
mod cross_run_scaling;
#[path = "debug_compile_time.rs"]
mod debug_compile_time;
#[path = "default_metaprogram.rs"]
mod default_metaprogram;
#[path = "deferred_calls.rs"]
mod deferred_calls;
#[path = "deps.rs"]
mod deps;
#[path = "destroyed_workspaces.rs"]
mod destroyed_workspaces;
#[path = "diagnostic_codes.rs"]
mod diagnostic_codes;
#[path = "diagnostic_conversion_hints.rs"]
mod diagnostic_conversion_hints;
#[path = "diagnostic_name_hints.rs"]
mod diagnostic_name_hints;
#[path = "diagnostic_paths.rs"]
mod diagnostic_paths;
#[path = "diagnostic_suggestions.rs"]
mod diagnostic_suggestions;
#[path = "diagnostics.rs"]
mod diagnostics;
#[path = "doc_import_dir.rs"]
mod doc_import_dir;
#[path = "doc_model_inserts.rs"]
mod doc_model_inserts;
#[path = "doc_model_links.rs"]
mod doc_model_links;
#[path = "emit_references.rs"]
mod emit_references;
#[path = "examples.rs"]
mod examples;
#[path = "exit_paths.rs"]
mod exit_paths;
#[path = "exported_variables.rs"]
mod exported_variables;
#[path = "failed_run_not_replayed.rs"]
mod failed_run_not_replayed;
#[path = "file_calls.rs"]
mod file_calls;
#[path = "framework_dlopen.rs"]
mod framework_dlopen;
#[path = "freestanding.rs"]
mod freestanding;
#[path = "host_runs.rs"]
mod host_runs;
#[path = "http_routes.rs"]
mod http_routes;
#[path = "http_wasi.rs"]
mod http_wasi;
#[path = "insert_scope.rs"]
mod insert_scope;
#[path = "intercepted_front_end.rs"]
mod intercepted_front_end;
#[path = "interp_counters.rs"]
mod interp_counters;
#[path = "interpreter_assertions.rs"]
mod interpreter_assertions;
#[path = "language_contracts.rs"]
mod language_contracts;
#[path = "large_data.rs"]
mod large_data;
#[path = "late_type_table.rs"]
mod late_type_table;
#[path = "llvm_inbounds.rs"]
mod llvm_inbounds;
#[path = "llvm_ir_shape.rs"]
mod llvm_ir_shape;
#[path = "llvm_pointer_facts.rs"]
mod llvm_pointer_facts;
#[path = "loaded_import_scope.rs"]
mod loaded_import_scope;
#[path = "meaning_rules.rs"]
mod meaning_rules;
#[path = "message_order.rs"]
mod message_order;
mod message_reads;
#[path = "missing_prerequisites.rs"]
mod missing_prerequisites;
#[path = "module_compat.rs"]
mod module_compat;
#[path = "module_replacement.rs"]
mod module_replacement;
#[path = "module_roots.rs"]
mod module_roots;
#[path = "n_bit_targets.rs"]
mod n_bit_targets;
#[path = "named_import_run_context.rs"]
mod named_import_run_context;
#[path = "native_link_always.rs"]
mod native_link_always;
#[path = "output_over_sources.rs"]
mod output_over_sources;
#[path = "overload_resolution.rs"]
mod overload_resolution;
#[path = "overloads.rs"]
mod overloads;
#[path = "plugin_build_options.rs"]
mod plugin_build_options;
#[path = "plugin_interp.rs"]
mod plugin_interp;
#[path = "plugin_registration.rs"]
mod plugin_registration;
#[path = "plugins.rs"]
mod plugins;
#[path = "poly_instance_keys.rs"]
mod poly_instance_keys;
#[path = "probe_copies.rs"]
mod probe_copies;
#[path = "provided_imports.rs"]
mod provided_imports;
#[path = "run_budget.rs"]
mod run_budget;
#[path = "run_executable.rs"]
mod run_executable;
#[path = "runtime_config.rs"]
mod runtime_config;
#[path = "sandbox_host.rs"]
mod sandbox_host;
#[path = "shared_library.rs"]
mod shared_library;
#[path = "stack_capture.rs"]
mod stack_capture;
#[path = "static_libraries.rs"]
mod static_libraries;
#[path = "storage.rs"]
mod storage;
#[path = "struct_argument_conversion.rs"]
mod struct_argument_conversion;
#[path = "symbol_order.rs"]
mod symbol_order;
mod target_runs;

#[path = "terminal_output.rs"]
mod terminal_output;
#[path = "type_table.rs"]
mod type_table;
#[path = "unit_records.rs"]
mod unit_records;
#[path = "unwritten_output.rs"]
mod unwritten_output;
#[path = "void_ifx.rs"]
mod void_ifx;
#[path = "waiting_conditionals.rs"]
mod waiting_conditionals;
#[path = "wild_pointers.rs"]
mod wild_pointers;
#[path = "windows_exports.rs"]
mod windows_exports;
#[path = "workspace_options.rs"]
mod workspace_options;
#[path = "workspace_targets.rs"]
mod workspace_targets;

#[test]
fn every_test_file_is_built() {
    test_support::layout::assert_every_test_file_is_built(env!("CARGO_MANIFEST_DIR"));
}

#[path = "workspace_warnings.rs"]
mod workspace_warnings;
