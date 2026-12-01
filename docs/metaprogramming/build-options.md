# Build options and the metaprogram API

This page says what jaic does with each `Build_Options` and `Build_Options_During_Compile` field and each `compiler_*` procedure. jaic never drops a request silently. It honours the request, or the metaprogram stops with an error that names the unavailable feature.

```jai
options := get_build_options(w);
options.output_type = .EXECUTABLE;
options.array_bounds_check = .OFF;
set_build_options(options, w);
```

## How each option is handled

- **Honoured:** output type, names and paths, `import_path`, linker arguments, `os_target`/`cpu_target`, `intermediate_path`, `entry_point_name`, the runtime checks, `stack_trace`, `dead_code_elimination`, `backtrace_on_crash`, `minimum_os_version`, frame pointer and red zone switches, `emit_debug_info`, `temporary_storage_size` and the `Llvm_Options` switches.
- **Rejected** with a `require` error: `interactive_bytecode_debugger`, raw `llvm_options.command_line`, `disable_mem2reg`, memory breakpoints, `developer_debug`, another workspace's `get_runtime_info`, and `add_build_string` with another workspace's message.
- **Accepted and ignored:** options with no meaning here. These are the bytecode inliner, `write_added_strings` and `use_natvis_compatible_types`. CodeView names are always natvis-compatible, see [debugger visualizers](../tools/debugger-visualizers.md).

When you call `set_build_options` (`stdlib/Compiler/options.jai`):

- It stores the options. Then `check_build_options` reports each field this call changed to a value jaic does not act on. It reports each once, at the caller's `loc` {#bo.1}.
- Options left at defaults, or set to values jaic acts on, say nothing. Examples are `text_output_flags = 0`, `enable_bytecode_inliner = true` and `set_optimization(*options, .OPTIMIZED_SMALL)` {#bo.4}.
- What jaic cannot do at all stops the metaprogram with an error {#bo.5}.

### Command-line options and build profiles

- Before `set_build_options`, a workspace reports the command line's options (`-o`, `-O0..-O3`, `-no_debug_info`, `-no_dce`, ...) and builds with them. This holds for the top-level program and for the first workspace that plugins compile. Other workspaces start at defaults.
- A plugin that gets, edits and sets keeps the command line. One that sets a field overrides it.
- `create_workspaces`, `Workspaces::start_from` and `start_first_created_from` install the command-line options {#bo.17}.
- A build profile (`-build_settings`, which `jacket build --release` passes) reaches options only through `apply_build_profile` ([Build_Profile](../extensions/build-profile.md)).
- jaic's settings prelude writes the profile into the main file's workspace before its compile-time code runs. So `get_build_options` in the main file's compile-time code reports the profile's settings.
- A workspace that a metaprogram creates starts from the defaults until the metaprogram calls `apply_build_profile`. Without that call the build may end with `unapplied-build-profile` ([build profiles](../tools/build-profiles.md#the-builds-settings)).

### Output location

The program's own workspace reports its output location {#bo.16}:

- `output_executable_name` is the main file's stem.
- `output_path` is its absolute directory with a trailing `/`.
- `intermediate_path` is `<output_path>.build`.

`forward_options` does not send the derived `intermediate_path` back. A workspace from `compiler_create_workspace` starts with empty names and paths.

`intermediate_path` holds the object files and the IR or bitcode that a metaprogram asks for {#bo.8}.

### Entry point, crash handler, OS version

- `entry_point_name` names the starting procedure instead of `main` {#bo.9}. A `#run` or metaprogram may set it on the workspace being compiled. `-interp` and native builds read it back before picking the entry point.
- `runtime_support_definitions` and `backtrace_on_crash` become `Runtime_Support` module parameters.
- `ENABLE_BACKTRACE_ON_CRASH` installs `Runtime_Support_Crash_Handler`. `Build_Options` defaults it to `ON`, so a metaprogram's build has the handler. A plain `jaic` build has it only with `-backtrace_on_crash` (`jacket test` passes that for native tests). It is off for WebAssembly, which has no signals {#bo.10}.
- `minimum_os_version` (`major.minor`) is the deployment version in a macOS triple, and the link adds `-mmacosx-version-min` {#bo.11}. `MACOSX_DEPLOYMENT_TARGET` applies when no `minimum_os_version` was forwarded.

### Code generation

`enable_frame_pointers`, `disable_redzone`, `llvm_options.disable_inlining` and `enable_tail_calls` become function attributes {#bo.12}.

Unrolling, vectorization and merging are pass switches. `function_sections` applies on ELF only. `.OS` and `.OZ` run `default<Os>` and `default<Oz>`. `JAIC_CODEGEN_UNITS=1` asks for whole-program optimization ([LLVM backend](../native/llvm-backend.md)).

### Custom link commands

With `use_custom_link_command`, `write_output` writes objects instead of linking. It then queues `PHASE READY_FOR_CUSTOM_LINK_COMMAND` with the object files, libraries and `executable_name`. The metaprogram links and calls `compiler_custom_link_command_is_complete(w, exit_code)`.

- `support_object_files` is empty because jaic links no support objects {#bo.6}.
- A non-zero exit code fails the build. So does asking for the next message without reporting the link {#bo.7}.
- On the top-level program, which has no message receiver, a custom link is an error.
- The next step sends `POST_WRITE_EXECUTABLE`, with `linker_exit_code` and, when that is non-zero, `executable_write_failed`. Then it sends `COMPLETE`.

## Target constants

- `IS_CROSS_COMPILING` compares the workspace's target OS and CPU with the compiler host. Child workspaces resolve it independently.
- `MACHINE_OPTIONS_SIZE` (128) is the byte capacity of `Build_Options.machine_options`. Architecture option records must fit it.

## Messages and reports

- `ERROR_CONTINUABLE` prints `error:`, lets the metaprogram go on, and fails the build with exit code 1 {#bo.3}.
- `compiler_begin_intercept`'s `SKIP_DECLARATIONS`, `SKIP_PROCEDURE_HEADERS`, `SKIP_PROCEDURE_BODIES`, `SKIP_STRUCTS` and `SKIP_OTHERS` remove those kinds from `TYPECHECKED` messages, including `all`. A message left empty is not sent {#bo.2}.
- `DO_PERFORMANCE_REPORT_RUNS` and `DO_PERFORMANCE_REPORT_POLYMORPHS` ask for a `PERFORMANCE_REPORT`.
  - It is sent once per compiled workspace, after every other message and right before `COMPLETE` {#bo.14}.
  - It is not sent if neither flag was given or the workspace failed.
  - The flag decides which section is filled (`run_directive_report`, `polymorph_report.records`). The other has `reported = false`.
  - `time_report`, `bytecode_report` and the solve counts are always there.
- `DEBUG_DUMP` is sent for each lowered `#dump` procedure, with no flag needed {#bo.15}.
  - It comes after the last `TYPECHECKED_ALL_WE_CAN` and before `ALL_TARGET_CODE_BUILT`.
  - `dump_text` is a heading and a jaic IR listing. The format changes with the IR, so print it and do not parse it.
  - A polymorphic `#dump` procedure is dumped per instance.
  - An unintercepted workspace prints nothing.
- `FAILED_IMPORT` is sent to an intercepting metaprogram when an import finds no module (`status = .NOT_FOUND`, `host_module_name`, `target_module_name`), right before `ERROR`. It is still a compile error unless the metaprogram answers with `provide_import` {#bo.13}.

## Changing it

- `set_build_options` is bound to `build/public_api/options.rs`. It reads each field through the declared `Build_Options` layout and hands it to `Workspaces::set_text`, `set_flag`, `set_number` or `append_list`. The `Workspace_*` enums in `builtin_keys.rs` key them, so a field cannot be read and then dropped ([compiler builtins](../compiler/stdlib-contract.md#compiler-builtins)).
- Every field jaic acts on goes through the typed workspace-option builtins.
- A new option jaic acts on: add the field to `Build_Options` (`stdlib/Compiler/contract-records.jai`), list it in `options.rs` (`NUMBERS`, `FLAGS` or `TEXTS`), add a key to the matching `Workspace*` enum in `builtin_keys.rs`, handle it in `Workspaces::set_*`, and read it in `new_compiler` (sema) or `LlvmBackend::prepare`.
- An option jaic cannot honour: return a `Trap` with a clear message from `options.rs::set`.
- `LlvmBackend::prepare` (`crates/jaic-cli/src/main.rs`) turns settings into `jaic_native::Options`. Frame pointers, red zone, inlining and tail calls become function attributes in `apply_codegen_attributes`.
- The command-line settings come from `requested_settings` in `crates/jaic-cli/src/run.rs`.
- `option_snapshot.rs` carries the full options between compilers. Another backend implements `OutputBackend::write_objects` for custom links.
- `MACHINE_OPTIONS_SIZE` is in `sema/mod.rs`.

See [compiler module](compiler-module.md) and [workspaces](workspaces.md).
