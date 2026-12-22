#!/usr/bin/env python3
"""Run every library test of the crates with unsafe code under Miri, except the ones listed in SKIP.

    python3 tools/ci/run_miri.py [extra cargo-nextest arguments]
    python3 tools/ci/run_miri.py --check

Coverage is opt-out: a new test runs under Miri unless a `SKIP` entry names it, and every entry says
why (Miri cannot call foreign functions, run inline assembly or switch stacks, and some tests are
too slow to interpret). The tests run through `cargo miri nextest run --profile miri`
(.config/nextest.toml): each in its own interpreter, so one that reaches something Miri cannot do
fails alone instead of ending the run, and one that runs for minutes is cut off and reported.
`--check` lists the tests (under Miri, so it shares the run's build) and fails when an entry has no
reason or matches no test, so the list cannot go stale. CI runs it as the `miri` job of
.github/workflows/sanitizers.yml.

The compiler is safe Rust except for a few modules. The workspace denies `unsafe_code` and `unsafe_op_in_unsafe_fn`, so new unsafe code compiles only inside a module that opts in with `#![allow(unsafe_code)]` (or, for one item, `#[allow(unsafe_code, reason = "...")]`). Every `unsafe` block carries a `// SAFETY:` comment saying why it holds. `jaic-cli`, `jailint` and `jacket-config` forbid unsafe code outright.

The unsafe code is of three kinds, and each is tested the way its kind allows.

## Program memory

The interpreter runs a program the way the CPU would: a program pointer is a host address, and loads, stores and copies go through it unchecked, so a wild pointer corrupts or faults as in the program's native build. The fault reaches the crash handler, which turns it into a trap.

Every such access goes through `jaic::program_memory`:

- `ProgramMemory` loads and stores scalars, reads and writes integers in either byte order, copies, fills, compares, and hands out aligned atomics. Making one is `unsafe`: the maker vouches for the addresses passed to it. The interpreter makes one in `Interp::new`; after that its methods are safe, and the rest of the interpreter has no `unsafe` for program memory.
- `Registers` is a frame's registers, 64-bit words on the interpreter stack.
- `HeapBlock` is a zeroed heap allocation the program may use as its memory.

The module calls no foreign code, so it runs under Miri (`tools/ci/run_miri.py`) and has a fuzz target, `program_memory`, which drives it with random operations over a buffer and compares each result with the same operation on a slice.

## Foreign code and the operating system

Signals and exception handlers, guard pages, threads, fibers, page mappings, `dlopen`, native calls and Win32. Miri cannot run any of it. Each module keeps the foreign calls as thin as it can and puts the logic beside them in safe code, which is tested on its own.

System calls go through maintained crates where one wraps them: `rustix` for page mappings, the page size, pipes and the terminal size on Unix, `windows-sys` for Win32 declarations, and `libloading` for opening the code generation library. Hand-written `extern` blocks remain where no crate fits: the C functions a program's own foreign calls reach (the `printf` family, `malloc`), raw `read` and `write` on addresses the kernel must check, `dlopen` and `dlsym` handed to programs, signal handlers that redirect a faulting thread, and stack switching.

| Module | What it calls |
| --- | --- |
| `jaic::interp::native` (and below) | `dlopen`/`LoadLibrary`, calls into C through trampolines, C callbacks, waits, `long double` helpers, Win32 |
| `jaic::interp::threads` (and below) | pthreads and Win32 threads |
| `jaic::interp::crash`, `guard` | signal and exception handlers, stack guard pages |
| `jaic::interp::probe` | whether pages are mapped (`mincore`, `VirtualQuery`) |
| `jaic::interp::host_pages` | reserving, committing and protecting pages |
| `jaic::interp::fibers`, `jaic::fiber` | switching stacks |
| `jaic::interp::host_insts` | machine instructions (`rdtsc`, `cpuid`, ...) as inline assembly |
| `jaic::interp::last_error`, `process`, `posix::native` | `errno` and `GetLastError`, `atexit` and `_exit`, the host libc |
| `jaic::memory_limit` | the counting global allocator and its `malloc` replacements |
| `jaic::priority` | lowering a thread's priority on Windows (`SetThreadPriority`) |
| `jaic-debug`: `stdio_windows` | pointing the standard handles at pipes for `-debug_compile_time=stdio` |
| `jaic-native`: `backend`, `malloc_zone` | opening the LLVM backend library, the macOS malloc zone |
| `jaic-backend` | the C entry points the backend library exports |
| `jai-language-server`: `large_alloc`, `windows_alloc` | the server's allocator hooks |
| `jai-wasm`: `play_exports`, `language_server`, `host_bridge` | WebAssembly exports and imports |
| `jaic-toolchain`: `quiet_crash` | clearing a child's crash reporter ports |

The memory limit is an example of the split: its accounting (`Budget`) and its report (`overrun_message`) are plain code with Miri tests, and only the write to standard error and the exit go through `sys`.

## The LLVM C API

inkwell covers most of LLVM safely. The calls it lacks (debug-info builders, module splitting, section names, command-line options, byte GEPs) live in `jaic-llvm`'s `llvm_c` module, the crate's only unsafe code. It calls foreign code, so Miri cannot run it; the backend's tests cover it.

## Smaller pieces

A few items outside those modules opt in one at a time, each with a reason:

- `jaic::interp::frames` and `threads_inline`: a procedure's compiled frame is borrowed past the borrow of the interpreter, which keeps every frame until it is dropped.
- `jaic::interp::window` and `read_only`: zeroing pages the window or reservation owns.
- `jaic::record_build`: a slice over memory the builder allocated and the program has not seen yet.
- `jaic::progress`: setting an environment variable before other threads start, asking the terminal for its width, and the `SIGINT` and `SIGTERM` handler that hands over relayed output before the process ends.
- `jaic::ide::rebase` and `jaic-syntax`'s `ast::relocate`: editing syntax-tree nodes in place through their shared pointers.
- `jaic-syntax`'s `intern` (the symbol table) and `source` (the file table): lock-free and interior-mutable tables. `source`'s small tests run under Miri; `intern`'s tests and `source`'s randomised ones take longer than Miri's cut-off and are skipped.

## Adding unsafe code

Put it in the module of its kind, behind a safe function, with a `// SAFETY:` comment on each block. Its unit tests run under Miri by default: `tools/ci/run_miri.py` runs every library test of the crates in its `CRATES` list, except those its `SKIP` table names, each with the reason Miri cannot run it. A new safe wrapper over unsafe code also gets a fuzz target (`fuzz/`, `tools/fuzz/fuzz.py`). Foreign code stays a thin wrapper, with its logic in safe code that tests can reach.
"""

import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import rust

# The crates whose library tests run under Miri: those the sanitizers job tests.
CRATES = ["jaic", "jaic-syntax", "jai-language-server", "jailint", "jacket-config"]

# Why a test is left out. A name filter matches every test whose name contains it.
SLOW = "too slow under Miri (over three minutes)"
# `Interp::new` for a host that links native code first looks up the host C library's wait
# functions (`native::waits::prepare`), through `dlopen`. Every test that builds such an
# interpreter, including each one that compiles a program, stops there.
DLOPEN = "builds an interpreter that links native code, whose start-up opens the C library with dlopen, a foreign call Miri cannot make"
SIGNALS = "installs signal handlers (sigaction), which Miri does not implement"
PROTECTION = "maps memory with a protection other than read-write (guard pages, no-access reservations), which Miri does not support"
ARENA = "allocates from the interpreter's heap, whose address space is reserved with no access and committed page by page, which Miri does not support"
PAGE_MAP = "checks addresses against the kernel's page map (/proc/self/maps), which describes Miri's own process instead of the memory the test made"
NAN_BITS = "compares NaN bit patterns with the host's, which Rust leaves unspecified and Miri randomizes"
ASSEMBLY = "runs inline assembly, which Miri does not support"
PRIORITY = "lowers its worker threads' priority (setpriority), which Miri does not implement"
SPAWN = "starts a child process (posix_spawn), which Miri cannot do"
STACK_SWITCH = "switches native stacks through the assembled fiber routines, foreign code Miri cannot run"
SOCKET_PAIR = "starts a child process over a socket pair of a type Miri does not implement (socketpair supports only stream sockets)"
PSEUDO_TERMINAL = "opens a pseudo-terminal with open flags Miri does not support (O_NOCTTY)"
CROSSBEAM = "runs on the rayon pool, whose crossbeam-epoch list retags a whole node through a pointer to its first field, a Stacked Borrows violation inside that dependency"

SKIP: dict[str, dict[str, str]] = {
    "jaic": {
        "fiber::tests::a_prepared_fiber_runs_and_resumes": STACK_SWITCH,
        "fiber::tests::the_machine_code_copies_match_the_assembled_routines": "reads functions' machine code through their addresses, which have no bytes in Rust's memory model",
        "ide::interval::tests::a_binary_result_holds_every_pair_and_is_exact_where_the_corners_decide_it": SLOW,
        "ide::interval::tests::comparisons_are_decided_only_when_every_pair_agrees_everywhere": SLOW,
        "ide::owned::tests::a_long_log_finds_the_facts_at_a_position_by_reading_few": SLOW,
        "interp::arith::tests::float_operations_match_native_arithmetic": NAN_BITS,
        "interp::arith::tests::float_width_changes_round_to_the_target": NAN_BITS,
        "interp::code::flow::tests::straightening_matches_the_vector_per_block_passes": SLOW,
        "interp::contention_tests::": DLOPEN,
        "interp::crash::tests::a_fault_in_a_narrow_programs_call_names_the_programs_address": SIGNALS,
        "interp::crash::tests::a_fault_is_reported_from_a_small_alternate_stack": SPAWN,
        "interp::crash::tests::foreign_calls_nest_and_restore_the_outer_call": SIGNALS,
        "interp::crash::tests::skipping_the_core_dump_makes_the_process_undumpable": "sets the process's dumpable flag (prctl), which Miri does not implement",
        "interp::executable_path::tests::command_line_parser_keeps_native_success_and_error_semantics": DLOPEN,
        "interp::executable_path::tests::explicit_program_arguments_are_not_replaced_by_the_executable_path": DLOPEN,
        "interp::executable_path::tests::omitted_interpreter_arguments_still_name_the_windows_executable": DLOPEN,
        "interp::executable_path::tests::the_command_line_of_a_32_bit_program_is_in_its_memory": DLOPEN,
        "interp::fibers::tests::a_native_stack_grows_to_its_full_depth": PROTECTION,
        "interp::foreign::native_handoff_tests::": DLOPEN,
        "interp::globals::tests::a_large_block_reads_zero_after_the_allocator_reused_memory": PROTECTION,
        "interp::guard::tests::a_closure_that_does_not_fault_returns_its_value": SIGNALS,
        "interp::guard::tests::a_wild_read_and_write_come_back_as_faults": PROTECTION,
        "interp::guard::tests::panics_pass_through_the_guard": SIGNALS,
        "interp::guard::tests::the_thread_keeps_running_and_guards_nest": PROTECTION,
        "interp::heap_arena::tests::a_block_made_from_joined_free_blocks_has_no_guard_left_inside": ARENA,
        "interp::heap_arena::tests::a_freed_block_is_marked_until_it_is_handed_out_again": ARENA,
        "interp::heap_arena::tests::a_freed_block_stays_readable": ARENA,
        "interp::heap_arena::tests::a_guard_follows_every_block": ARENA,
        "interp::heap_arena::tests::a_large_block_is_marked_free_and_taken_back_to_the_granule": ARENA,
        "interp::intrinsics::tests::overflow_intrinsics_match_checked_arithmetic_at_the_edges": DLOPEN,
        "interp::intrinsics::tests::wide_floats_are_stored_in_the_programs_byte_order": DLOPEN,
        "interp::native::library_name_tests::versioned_soname_opens_verbatim": DLOPEN,
        "interp::native::stubs::tests::stubs_are_evenly_spaced_and_only_later_ones_are_mapped": PROTECTION,
        "interp::native::waits::tests::": DLOPEN,
        "interp::native_frame::tests::a_call_with_a_large_frame_is_measured_at_the_stack_it_uses": ASSEMBLY,
        "interp::native::wide::arch::tests::": ASSEMBLY,
        "interp::posix::tests::the_tables_agree_with_the_stdlib_declarations": DLOPEN,
        "interp::probe::tests::a_protected_page_in_the_middle_of_a_known_mapping_is_found": PAGE_MAP,
        "interp::probe::tests::copies_readable_memory_and_refuses_the_rest": PAGE_MAP,
        "interp::probe::tests::memory_intrinsics_preserve_overlap_and_empty_ranges": DLOPEN,
        "interp::probe::tests::read_vec_copies_readable_memory_and_refuses_garbage_lengths": PAGE_MAP,
        "interp::probe::tests::released_memory_is_checked_again": PAGE_MAP,
        "interp::probe::tests::stale_mapping_cache_cannot_fault_compiler_memory_transfers": SPAWN,
        "interp::probe::tests::writes_writable_memory_and_refuses_the_rest": PAGE_MAP,
        "interp::sandbox::objc::tests::classes_are_interned_apart_from_selectors": ARENA,
        "interp::sandbox::objc::tests::only_framework_libraries_open": ARENA,
        "interp::sandbox::objc::tests::selectors_are_interned_and_named": ARENA,
        "interp::sandbox::objc::tests::sends_answer_null_except_class_and_superclass": ARENA,
        "interp::sandbox::tests::a_host_folder_is_listed_by_its_full_name_and_from_inside_it": ARENA,
        "interp::sandbox::tests::a_narrow_programs_arguments_reach_the_child": SOCKET_PAIR,
        "interp::sandbox::tests::a_stream_syncs_and_truncates_through_its_descriptor": ARENA,
        "interp::sandbox::tests::an_exclusive_stream_open_refuses_an_existing_file": ARENA,
        "interp::sandbox::tests::c_numeric_locale_queries_and_unsupported_locales_stay_in_the_sandbox": ARENA,
        "interp::sandbox::tests::c_numeric_range_errors_set_errno_and_success_does_not_clear_it": ARENA,
        "interp::sandbox::tests::darwin_error_and_realpath_names_are_served": ARENA,
        "interp::sandbox::tests::darwin_file_records_match_stat_and_dirent_layouts": ARENA,
        "interp::sandbox::tests::directory_streams_list_dot_entries_then_the_contents": ARENA,
        "interp::sandbox::tests::file_descriptors_write_read_seek_and_report_errors": ARENA,
        "interp::sandbox::tests::ftruncate_sets_the_length_and_fsync_checks_the_descriptor": ARENA,
        "interp::sandbox::tests::hard_links_share_contents_and_count_in_stat": ARENA,
        "interp::sandbox::tests::linux_stat_syscalls_reach_the_virtual_file_system": ARENA,
        "interp::sandbox::tests::mappings::": PROTECTION,
        "interp::sandbox::tests::metadata::chmod_changes_the_permission_bits_that_stat_reports": ARENA,
        "interp::sandbox::tests::metadata::flock_orders_descriptors_that_open_the_same_file": ARENA,
        "interp::sandbox::tests::metadata::statvfs_describes_one_volume_for_every_path": ARENA,
        "interp::sandbox::tests::metadata::utimensat_sets_the_modification_time_that_stat_reports": ARENA,
        "interp::sandbox::tests::mkdir_and_rmdir_enforce_the_directory_rules": ARENA,
        "interp::sandbox::tests::mkdtemp_fills_the_template_with_a_new_directory": ARENA,
        "interp::sandbox::tests::open_flags_and_errors_follow_the_darwin_target": ARENA,
        "interp::sandbox::tests::open_flags_decide_creation_truncation_and_access": ARENA,
        "interp::sandbox::tests::process_creation_and_shared_memory_are_refused": ARENA,
        "interp::sandbox::tests::realpath_fills_the_given_buffer_or_allocates_one": ARENA,
        "interp::sandbox::tests::rename_moves_a_directory_with_everything_in_it": ARENA,
        "interp::sandbox::tests::rename_over_a_directory_fails": ARENA,
        "interp::sandbox::tests::stat_access_and_chmod_describe_files_and_directories": ARENA,
        "interp::sandbox::tests::stdin_end_marker_is_consumed_by_the_read_that_finds_nothing": ARENA,
        "interp::sandbox::tests::stdin_getline_grows_a_small_buffer_and_read_takes_descriptor_zero": ARENA,
        "interp::sandbox::tests::stdin_reads_lines_and_characters_until_the_end": ARENA,
        "interp::sandbox::tests::stdin_wants_data_only_while_a_read_would_find_too_little": ARENA,
        "interp::sandbox::tests::symbolic_links_are_followed_by_paths_and_reported_by_lstat_and_readlink": ARENA,
        "interp::sandbox::tests::sysconf_queries_follow_the_programs_posix_target": ARENA,
        "interp::sandbox::tests::unlink_remove_and_rename_move_files_and_keep_their_identity": ARENA,
        "interp::sandbox::tests::working_directory_follows_chdir_and_resolves_relative_paths": ARENA,
        "interp::thread_sync::tests::many_mutexes_and_threads_coming_and_going_keep_each_lock_with_its_owner": SLOW,
        "interp::threads::pthread_name_tests::": DLOPEN,
        "interp::threads::shared::native_handoff_tests::a_reentrant_blocking_callback_returns_to_the_existing_short_call_policy": DLOPEN,
        "interp::threads::slot_tests::": DLOPEN,
        "interp::threads::win32::tests::": DLOPEN,
        "interp::threads::worker_lifetime_tests::a_lock_and_a_thunk_handed_to_c_keep_the_loop_that_does_not_watch_blocks": DLOPEN,
        "interp::threads::worker_lifetime_tests::compiler_keeps_its_owned_state_alive_through_interpreter_teardown": DLOPEN,
        "interp::threads::worker_lifetime_tests::making_a_thread_watches_blocks": DLOPEN,
        "interp::threads::worker_lifetime_tests::teardown_reaps_a_never_started_suspended_worker": DLOPEN,
        "interp::threads::worker_lifetime_tests::teardown_reaps_a_worker_blocked_in_interpreted_sleep": DLOPEN,
        "interp::threads::worker_lifetime_tests::teardown_reaps_a_worker_returning_from_a_finite_native_call": DLOPEN,
        "interp::threads::worker_lifetime_tests::the_interpreter_reads_the_flag_its_scheduler_raises": DLOPEN,
        "interp::threads_inline_tests::": DLOPEN,
        "interp::window::tests::": PROTECTION,
        "ir::legalize::tests::a_backend_with_the_capability_gets_the_program_as_it_is": DLOPEN,
        "ir::legalize::tests::a_big_endian_target_is_left_alone": DLOPEN,
        "ir::legalize::tests::halves_compute_what_the_128_bit_operations_do": DLOPEN,
        "ir::legalize::tests::missing_float_operations_call_their_soft_routines": DLOPEN,
        "ir::legalize::tests::what_needs_a_missing_routine_is_a_gap": DLOPEN,
        "parse_ahead::tests::relocated_parse_equals_serial_parse": SLOW,
        "pool::tests::a_panicking_task_panics_the_caller_without_a_hang": CROSSBEAM,
        "pool::tests::results_are_consumed_in_order_whatever_order_they_finish": CROSSBEAM,
        "pool::tests::the_first_error_stops_the_consuming_and_comes_back": CROSSBEAM,
        "progress::capture::unix::tests::output_still_in_the_pseudo_terminal_survives_a_signal": PSEUDO_TERMINAL,
        "record_build::tests::": DLOPEN,
        "records::tests::the_table_of_records_has_a_quarter_spare_at_most": SLOW,
        "sema::asm::catalog::tests::every_listed_mnemonic_is_accepted_and_described": SLOW,
        "sema::asm::catalog::tests::the_table_covers_every_accepted_spelling": SLOW,
        "sema::body_failure_tests::": DLOPEN,
        "sema::chunked::tests::at_most_one_chunk_of_room_is_unused": SLOW,
        "sema::code_export::state::tests::expression_types_are_kept_only_when_compile_time_code_can_read_them": DLOPEN,
        "sema::consteval::default_probe_tests::a_procedure_default_built_during_a_probe_is_lowered_with_the_program": DLOPEN,
        "sema::consteval::tests::contextual_type_probes_refuse_compile_time_execution": DLOPEN,
        "sema::consteval::tests::host_type_probes_refuse_isolated_and_twin_execution": DLOPEN,
        "sema::dependencies::tests::a_finished_body_missing_from_the_program_is_an_error": DLOPEN,
        "sema::import_trace::tests::": DLOPEN,
        "sema::proc_state::scramble_tests::placeholders_exist_only_under_a_seed_and_passes_never_see_them": DLOPEN,
        "sema::runtime_config::tests::a_declaration_records_the_size_it_read_and_passes_it_to_the_ones_that_use_it": DLOPEN,
        "sema::runtime_config::tests::declarations_that_read_no_runtime_storage_record_nothing": DLOPEN,
        "sema::state_groups::only_compiler_new_builds_state_groups": SLOW,
        "sema::view_slot_tests::": DLOPEN,
        "wide_float::tests::decimal_text_rounds_once_to_binary128": SLOW,
    },
    "jaic-syntax": {
        "ast::walk::tests::extent_of_a_unary_chain_is_linear": SLOW,
        "citations::tests::every_catalogued_source_has_a_url": SLOW,
        "doc_comments::model::tests::a_doc_link_names_what_an_imported_internal_module_declares_for_its_base_module": SLOW,
        "doc_comments::model::tests::a_public_top_level_insert_the_model_cannot_expand_is_reported_with_its_place": SLOW,
        "doc_comments::model::tests::a_type_alias_without_a_comment_says_where_the_docs_it_shows_are_written": SLOW,
        "doc_comments::model::tests::a_type_defined_differently_in_each_branch_keeps_every_definition": SLOW,
        "doc_comments::model::tests::a_type_item_carries_its_declaration_without_comments": SLOW,
        "doc_comments::model::tests::declarations_of_foreign_procedures_are_listed_as_bindings": SLOW,
        "doc_comments::model::tests::files_the_entry_never_loads_are_not_part_of_the_module": SLOW,
        "doc_comments::model::tests::links_that_name_nothing_are_listed_with_their_line": SLOW,
        "doc_comments::model::tests::module_parameters_come_with_their_docs": SLOW,
        "doc_comments::model::tests::private_types_a_public_item_names_become_private_items": SLOW,
        "doc_comments::model::tests::the_experimental_tag_is_a_flag_not_doc_text": SLOW,
        "doc_comments::model::tests::the_prelude_is_an_implicit_module": SLOW,
        "doc_comments::model::tests::what_a_top_level_insert_declares_is_documented_as_generated": SLOW,
        "docs::tests::markdown_tags_fences_and_links": SLOW,
        "docs::tests::targeted_links_include_their_closing_parenthesis": SLOW,
        "filesystem::tests::native_stamp_changes_when_an_edit_keeps_size_and_time": "sets a file's modified time, which Miri does not support",
        "intern::": SLOW,
        "lexer::tests::a_huge_here_string_can_be_stopped": SLOW,
        "lexer::tests::long_scans_that_are_not_stopped_still_lex_in_full": SLOW,
        "parser::tests::deferred::deferred_parts_of_the_standard_library_match_a_full_parse": SLOW,
        "parser::tests::recovery::deep_nesting_is_an_error_not_a_stack_overflow": SLOW,
        "parser::tests::recovery::recovery_from_unfinished_statements_takes_work_in_proportion_to_their_number": SLOW,
        "parser::tests::statements::a_stoppable_parse_ends_when_asked_even_inside_a_block": SLOW,
        "paths::tests::the_cache_starts_over_at_its_limit": SLOW,
        "source::tests::char_columns_agree_with_counting_from_the_line_start": SLOW,
        "source::tests::updating_after_random_edits_matches_a_full_rebuild": SLOW,
        "source::tests::utf16_positions_agree_with_the_original_on_random_text": SLOW,
    },
    "jai-language-server": {
        "auto_import::stdlib_reader::": PRIORITY,
        "auto_import::stdlib_store::tests::a_changed_stdlib_file_is_read_again": DLOPEN,
        "auto_import::stdlib_store::tests::a_damaged_file_is_ignored_and_replaced": DLOPEN,
        "auto_import::stdlib_store::tests::a_later_start_reads_no_stdlib_file_while_it_is_unchanged": DLOPEN,
        "auto_import::workspace_scanner::tests::the_thread_scans_are_used_while_their_files_are_unchanged": PRIORITY,
        "formatting::tests::a_program_that_runs_too_long_is_killed": SPAWN,
        "named_arguments::tests::incomplete_call_query_cannot_make_a_failed_body_executable": DLOPEN,
        "semantic::tests::parse_results_are_remembered_by_text": SLOW,
        "session::uri_alias_tests::alias_assembly_completion_retains_lexical_scope_names": DLOPEN,
        "session::uri_alias_tests::alias_call_hierarchy_uses_the_stored_document_records": DLOPEN,
        "session::uri_alias_tests::alias_public_hover_definition_and_completion_force_lexical_fallback": DLOPEN,
        "session::uri_alias_tests::locations_use_the_spelling_the_client_opened": DLOPEN,
        "session::workspace_diagnostics::tests::merging_a_large_file_is_not_quadratic": SLOW,
    },
    "jailint": {
        "migrate::tests::a_file_that_is_not_utf8_is_skipped_and_the_others_are_migrated": DLOPEN,
        "migrate::tests::a_migration_that_adds_an_error_is_left_out_and_the_rest_still_apply": DLOPEN,
        "migrate::tests::an_edit_recompiles_only_the_programs_that_load_the_edited_file": CROSSBEAM,
        "rules::lifetime_summary::tests::aligned_allocations_keep_their_origin_after_integer_round_up_and_ir_release": DLOPEN,
        "rules::lifetime_summary::tests::allocator_epoch_requires_returned_context_storage_after_ir_release": DLOPEN,
        "rules::lifetime_summary::tests::allocator_mode_guards_distinguish_allocate_resize_and_free": DLOPEN,
        "rules::lifetime_summary::tests::bodyless_pointer_contracts_follow_the_lexical_interface_not_abi_identity": DLOPEN,
        "rules::lifetime_summary::tests::check_handler::procedures_the_check_handler_calls_are_not_compile_time_only": DLOPEN,
        "rules::lifetime_summary::tests::descriptor_fields_are_defined_before_their_uses_not_unrelated_error_returns": DLOPEN,
        "rules::lifetime_summary::tests::descriptors::": DLOPEN,
        "rules::lifetime_summary::tests::destroy_heap_releases_allocator_data_without_treating_it_as_an_allocation": DLOPEN,
        "rules::lifetime_summary::tests::direct_temporary_provider_calls_preserve_allocate_mode_without_tainting_caps_or_free": DLOPEN,
        "rules::lifetime_summary::tests::empty_error_results_preserve_body_inferred_storage_without_notes": DLOPEN,
        "rules::lifetime_summary::tests::exact_cleanup::whole_pointer_cleanup_contracts_match_checked_bodies_on_host_and_windows": DLOPEN,
        "rules::lifetime_summary::tests::foreign_release_protocols_propagate_without_wrapper_notes": DLOPEN,
        "rules::lifetime_summary::tests::intrinsic_memory_and_vector_search_have_no_release_effects": DLOPEN,
        "rules::lifetime_summary::tests::kept::allocations_kept_through_a_parameter_or_a_global_are_kept_returns": DLOPEN,
        "rules::lifetime_summary::tests::minimum_and_maximum_effects_come_from_comparisons_and_component_choices": DLOPEN,
        "rules::lifetime_summary::tests::native_releases::": DLOPEN,
        "rules::lifetime_summary::tests::null_cleanup_paths_are_vacuous_but_unrelated_conditions_remain_possible": DLOPEN,
        "rules::lifetime_summary::tests::output_and_exit_effects_follow_bodies_and_standard_handle_values": DLOPEN,
        "rules::lifetime_summary::tests::pointee_resources_preserve_distinct_header_ownership": DLOPEN,
        "rules::lifetime_summary::tests::prepared::taking_one_places_address_again_adds_no_definition": DLOPEN,
        "rules::lifetime_summary::tests::release_may_provenance_follows_cursor_and_ambiguous_copies_without_guarantees": DLOPEN,
        "rules::lifetime_summary::tests::releases::": DLOPEN,
        "rules::lifetime_summary::tests::retains::stores_of_a_parameter_into_a_field_are_retained_through_wrappers": DLOPEN,
        "rules::lifetime_summary::tests::stdlib_allocations::": DLOPEN,
        "rules::lifetime_summary::tests::temporary_descriptor_contents_do_not_replace_their_storage_origin": DLOPEN,
    },
    "jacket-config": {
        "console::tests::a_hidden_child_still_runs": SPAWN,
        "env::tests::every_name_in_the_sources_is_declared": SLOW,
        "llvm::tests::prefixes_end_with_platform_defaults": SPAWN,
        "llvm::tests::the_homebrew_lld_keg_is_searched": SPAWN,
        "pattern::tests::pathological_patterns_stay_fast": SLOW,
    },
}

# The interpreter reaches program memory through host addresses (`ProgramMemory`), which is
# integer-to-pointer casting with exposed provenance.
FLAGS = ["-Zmiri-permissive-provenance"]


def listed(crate: str, env: dict[str, str]) -> list[str]:
    """The names of `crate`'s library tests."""
    out = subprocess.run(
        ["cargo", "miri", "test", "-q", "-p", crate, "--lib", "--", "--list", "--format", "terse"],
        check=True,
        capture_output=True,
        text=True,
        env=env, encoding="utf-8",
    ).stdout
    return [line.removesuffix(": test") for line in out.splitlines() if line.endswith(": test")]


def filterset(entries: dict[str, str]) -> str:
    """The nextest filter that runs every test except those `entries` names."""
    if not entries:
        return "all()"
    return "not (" + " | ".join(f"test({name})" for name in entries) + ")"


def problems(skip: dict[str, dict[str, str]], tests: dict[str, list[str]]) -> list[str]:
    """Each skip entry with no reason, or that matches none of its crate's tests."""
    found = []
    for crate, entries in skip.items():
        if crate not in tests:
            found.append(f"{crate}: not in CRATES")
            continue
        for name, reason in entries.items():
            if not reason.strip():
                found.append(f"{crate}: {name}: no reason")
            if not any(name in test for test in tests[crate]):
                found.append(f"{crate}: {name}: matches no test")
    return found


def main() -> int:
    env = rust.nightly_env()
    env["MIRIFLAGS"] = " ".join([env.get("MIRIFLAGS", ""), *FLAGS]).strip()
    if sys.argv[1:] == ["--check"]:
        found = problems(SKIP, {crate: listed(crate, env) for crate in CRATES})
        for line in found:
            print(line, file=sys.stderr)
        return 1 if found else 0

    status = 0
    for crate in CRATES:
        command = ["cargo", "miri", "nextest", "run", "--profile", "miri", "-p", crate, "--lib"]
        command += ["-E", filterset(SKIP.get(crate, {})), *sys.argv[1:]]
        print("+", " ".join(command), flush=True)
        status = subprocess.call(command, env=env) or status
    return status


if __name__ == "__main__":
    sys.exit(main())
