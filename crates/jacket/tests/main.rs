//! `jacket`'s integration tests, built as one binary so the compiler is linked once.
//! Every file in this folder is a module here, its own `[[test]]` in `Cargo.toml`, or a
//! support module another file declares; `every_test_file_is_built` fails otherwise.

#[cfg(unix)]
#[path = "android_apk.rs"]
mod android_apk;
#[path = "android_check.rs"]
mod android_check;
#[path = "android_real.rs"]
mod android_real;
#[path = "assert_output.rs"]
mod assert_output;
#[path = "board_tests.rs"]
mod board_tests;
#[path = "build_profiles.rs"]
mod build_profiles;
#[path = "changed_none.rs"]
mod changed_none;
#[path = "check_only_native_module.rs"]
mod check_only_native_module;
mod clean_user_cache;
#[path = "compile_coverage.rs"]
mod compile_coverage;
// Only the Unix-only build tests read the recorded arguments.
#[cfg(unix)]
#[path = "compiler_args.rs"]
mod compiler_args;
#[path = "completions.rs"]
mod completions;
#[path = "crash_output.rs"]
mod crash_output;
// `jacket debug` debugs programs on Linux and macOS.
#[cfg(unix)]
#[path = "debug_adapter.rs"]
mod debug_adapter;
#[cfg(unix)]
#[path = "debug_meta.rs"]
mod debug_meta;
#[path = "dep_bindings.rs"]
mod dep_bindings;
#[path = "dep_dedupe.rs"]
mod dep_dedupe;
#[path = "dep_direct.rs"]
mod dep_direct;
#[path = "dep_keeps_work.rs"]
mod dep_keeps_work;
#[path = "dep_package.rs"]
mod dep_package;
#[path = "dep_package_roots.rs"]
mod dep_package_roots;
#[path = "dep_policy.rs"]
mod dep_policy;
#[path = "dep_preconditions.rs"]
mod dep_preconditions;
#[path = "dep_submodules.rs"]
mod dep_submodules;
mod dep_support;
#[path = "dep_versions.rs"]
mod dep_versions;
#[path = "dep_workspace.rs"]
mod dep_workspace;
#[path = "doc_batch.rs"]
mod doc_batch;

#[path = "doc_declarations.rs"]
mod doc_declarations;
#[path = "doc_files.rs"]
mod doc_files;
#[path = "doc_generated.rs"]
mod doc_generated;
#[path = "doc_import_dir.rs"]
mod doc_import_dir;
#[path = "doc_module_identity.rs"]
mod doc_module_identity;
#[path = "doc_playground.rs"]
mod doc_playground;
#[path = "doc_project.rs"]
mod doc_project;
#[path = "doc_theme.rs"]
mod doc_theme;
#[path = "exact_subtests.rs"]
mod exact_subtests;
#[path = "exists_in_tests.rs"]
mod exists_in_tests;
#[path = "explain.rs"]
mod explain;
#[path = "failure_order.rs"]
mod failure_order;
#[path = "fmt_passthrough.rs"]
mod fmt_passthrough;
#[path = "forwarded_targets.rs"]
mod forwarded_targets;
#[path = "support/installed.rs"]
mod installed;
#[path = "interp_compile_errors.rs"]
mod interp_compile_errors;
#[path = "interp_working_directory.rs"]
mod interp_working_directory;
#[path = "ios_check.rs"]
mod ios_check;
#[path = "ios_real.rs"]
mod ios_real;
#[path = "jaic_suggestions.rs"]
mod jaic_suggestions;
#[path = "leak_report.rs"]
mod leak_report;
#[path = "lint_notes.rs"]
mod lint_notes;
#[path = "list_compile_read.rs"]
mod list_compile_read;
#[path = "list_compile_time.rs"]
mod list_compile_time;
#[path = "migrate.rs"]
mod migrate;
#[path = "named_targets.rs"]
mod named_targets;
#[path = "new_golden.rs"]
mod new_golden;
#[path = "new_output.rs"]
mod new_output;
#[path = "new_repository.rs"]
mod new_repository;
#[path = "output_folder.rs"]
mod output_folder;
#[path = "plain_timeouts.rs"]
mod plain_timeouts;
#[path = "prerequisites.rs"]
mod prerequisites;
#[path = "project_modules.rs"]
mod project_modules;
#[path = "run_bin.rs"]
mod run_bin;
#[path = "run_installed.rs"]
mod run_installed;
#[path = "start_failure.rs"]
mod start_failure;
#[path = "stopped_run_children.rs"]
mod stopped_run_children;
#[path = "target_catalogue.rs"]
mod target_catalogue;
#[path = "test_outputs.rs"]
mod test_outputs;
#[path = "tests_beside_code.rs"]
mod tests_beside_code;
#[path = "toolchain_pin.rs"]
mod toolchain_pin;
#[path = "version_closed_pipe.rs"]
mod version_closed_pipe;
#[path = "watch_folders.rs"]
mod watch_folders;
#[cfg(unix)]
#[path = "watch_help.rs"]
mod watch_help;
#[path = "watch_interrupt.rs"]
mod watch_interrupt;
#[path = "web_build.rs"]
mod web_build;
#[path = "workspace_cli.rs"]
mod workspace_cli;

#[test]
fn every_test_file_is_built() {
    test_support::layout::assert_every_test_file_is_built(env!("CARGO_MANIFEST_DIR"));
}
