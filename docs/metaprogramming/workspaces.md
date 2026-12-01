# Workspaces, metaprograms and plugins

Metaprograms (`build.jai`, `first.jai`) create workspaces, add sources, set build options and read compiler messages through `#compiler` primitives. The Jai API on top is in the [Compiler module](compiler-module.md). This page also covers `+Name` plugins.

```
jaic build.jai - arg1 arg2      # arg1 arg2 go to the metaprogram
jaic file.jai +Check            # compile file.jai with the Check plugin hooked in
```

## Workspaces

- Workspace 2 is the top-level program {#ws.1}. Workspace 1 is reserved, so the first workspace a metaprogram creates is 3 {#ws.2}.
- `compiler_create_workspace(name)` returns a new workspace id {#ws.3}.
- `get_current_workspace()` returns the workspace whose compile-time code is running {#ws.4}.
- `compiler_report(msg, loc, mode)` takes a mode:
  - 0 (`ERROR`) fails the compile {#ws.5}.
  - 2 and 3 (`WARNING`, `INFO`) go to the report sink {#ws.6}.
  - 1 (`ERROR_CONTINUABLE`) goes to the sink as an error and marks the current workspace failed.
- Sources that a `#run` adds to its own workspace are pulled right after that `#run`. An example is `add_build_string(s, -1)` to define a `#placeholder`. `run_top_level` is incremental {#ws.10}.
- `compiler_modify_procedure` calls are queued and applied at the start of the next step, so bodies are replaced before they are lowered {#ws.14}.
- The registry borrow is released while a compiler runs, so nested metaprograms work {#ws.9}.

### Messages and phases

A workspace advances when its events are read:

1. **Open to Checked.** The compiler loads the bootstrap and sources and runs their `#run`s. It emits FILE..., PHASE `ALL_SOURCE_CODE_PARSED`, and PHASE `TYPECHECKED_ALL_WE_CAN` {#ws.7}.
2. **New sources.** If the metaprogram calls `add_build_string` after `TYPECHECKED_ALL_WE_CAN`, the new sources load, new FILE events follow, and `TYPECHECKED_ALL_WE_CAN` is sent again {#ws.8}.
3. **Checked to Done.** The program is lowered, then PHASE `ALL_TARGET_CODE_BUILT` and `PRE_WRITE_EXECUTABLE` are sent. In an intercepted workspace the output is written on the next step, so what the metaprogram does on `PRE_WRITE_EXECUTABLE` comes first. A board plugin writes its linker script there. Then `POST_WRITE_EXECUTABLE` and COMPLETE are sent.

Event kinds:

- `FILE` (1), `IMPORT` (4) and `TYPECHECKED` (5) exist only for intercepted workspaces.
- `FILE` has int 0 = record, one per loaded file {#ws.11}.
- `TYPECHECKED` has int 0 = record, sent just before PHASE `TYPECHECKED_ALL_WE_CAN` {#ws.12}.
- `PHASE` (2) carries one of: 0 `ALL_SOURCE_CODE_PARSED`, 1 `TYPECHECKED_ALL_WE_CAN`, 2 `ALL_TARGET_CODE_BUILT`, 3 `PRE_WRITE_EXECUTABLE`, 4 `POST_WRITE_EXECUTABLE`, 5 `READY_FOR_CUSTOM_LINK_COMMAND`.
- `COMPLETE` (3) has int 0 = error code: 0 none, 1 failed {#ws.13}.

### Output

`jaic` and `jaic -interp` pass an LLVM backend. It writes an object file and links with `cc`. It uses `-shared` for `DYNAMIC_LIBRARY` and `ar` for `STATIC_LIBRARY`. `-interp` differs only in interpreting the top-level program, so a build metaprogram can launch what it builds.

- When `do_output` is set and `output_type != NO_OUTPUT`, `write_output` gets the IR program and `BuildSettings` (path `output_path/output_executable_name`).
- `jaic -check`, `jaic -interp -no_workspace_output`, the browser, jailsp and jailint pass no backend, so workspaces are only checked {#ws.15}. A metaprogram tells `-check` from a build by the missing `PRE_WRITE_EXECUTABLE` and `POST_WRITE_EXECUTABLE`.
- A created workspace that asks for an executable but has no `main` fails before anything is written or linked, under `jaic -check` too: ``error: workspace `lib` has no `main` procedure, so there is no executable to write``. A freestanding program, or one whose runtime defines no entry point, needs no `main`.
- Workspace 2's own settings decide whether `jaic` writes the top-level program. `set_build_options_dc(.{do_output = false})` therefore produces no output {#ws.16}. A build file that creates a workspace but leaves its own output on gets "has no `main` procedure" (exit 3), and the help suggests this call.
- Without a backend, `unwritten_output_hint` tells a workspace asking for output that it was not written. `jaic -check` warns ``warning: `jaic -check` does not write build/game (workspace `Build` asks for an executable)`` plus ``help: `jaic first.jai` (or `jaic first.jai -interp`) writes it``. `-no_workspace_output` and the tools say nothing {#ws.17}.

## Plugins

`jaic file.jai +Name` compiles `file.jai` with the plugin module `Name` hooked in {#plugin.1}. Profilers use plugins to instrument procedures, and lint plugins use them to inspect typechecked code.

- A plugin is a module with `get_plugin :: () -> *Metaprogram_Plugin`, exported or under `#scope_module`. File-scope factories are inaccessible {#plugin.2}.
- The hooks are `init`, `handle_one_option`, `before_intercept`, `add_source`, `message`, `finish`, `shutdown` and `log_help` (`Metaprogram_Plugin`, `stdlib/Compiler/workspace.jai`).
- `build_with_plugins` (`stdlib/Metaprogram_Plugins.jai`) drives the lifecycle {#plugin.3}:
  1. It creates the "Target Program" workspace and delivers options.
  2. It calls `before_intercept` and starts intercepting.
  3. It calls `add_source` and adds the file.
  4. It forwards every message to each plugin's `message` until `COMPLETE`.
  5. It calls `finish` and `shutdown`.
- A failed compilation, or an option no plugin accepts, makes jaic exit non-zero {#plugin.4}.

### Plugin options

- `+Name` may repeat, and each plugin gets its own options {#plugin.5}.
- Module parameters are part of the name: `'+Check(CHECK_BINDINGS=false)'` {#plugin.6}.
- Everything after `+Name` up to the next `+Name`, a lone `-` or `--` belongs to that plugin, as in `+tracy -min_size 1` {#plugin.7}. jaic's own options before the first plugin stay jaic's {#plugin.8}.
- An option nobody takes is a usage error (exit 2) {#plugin.9}.

### Running and writing the result

- With `-interp`, the plugin workspace is compiled as for a build, but its program is run instead of written (`run_instead_of_writing`, `take_program_to_run`). A workspace that asks for no output leaves nothing to run {#plugin.10}.
- `main`, or a plugin's `entry_point_name`, gets the arguments after `--`, and its status is jaic's.
- Without `-interp`, the plugin workspace's program is written to `-exe` (a bare name goes in the starting directory). Without `-exe`, it is written next to the source under the source's name {#plugin.11}.

## Bootstrap modules

- Every program implicitly loads two bootstrap modules {#prelude.1}:
  - Preload holds compiler-owned declarations such as `Type_Info`, `Allocator` and the intrinsics.
  - Runtime_Support holds the entry point, context initialisation and write helpers.
- Both are visible from every module {#prelude.2}.
- A program can import Runtime_Support itself with other arguments and gets its own instance {#prelude.3}. Without the entry point there is no exported `main`.
- `Context` is built from Preload's `FIRST_ADD_CONTEXT` first, resolved in Runtime_Support's scope (which defines `Context_Base`). Then every `#add_context` follows in load order {#prelude.4}.
- The intrinsics in `prelude/intrinsics.jai` are bound by name {#prelude.5}. See [intrinsics](../language/intrinsics.md).

Keep Preload declarative: no imports, `#run` or side effects. Runtime behaviour such as allocators, temporary storage and crash output belongs in Runtime_Support. Its module parameters are the contract with `load_bootstrap`.

## Changing it

- The Rust side is `crates/jaic/src/build.rs`. The embedder creates `Workspaces` with a `BuildEnv`: file system, base `Options`, an optional `OutputBackend`, arguments after `-`, a report sink and an optional `WorkspaceObserver`. The sink is told each message's severity, which is how `-quiet` drops warnings. [jailint](../tools/jailint.md) uses the observer to lint what a metaprogram builds.
- Public `#compiler` declarations bind to `Hook::PublicCompiler` through `build/public_api`, which validates the signature and resolves the real layouts. Handlers then call the typed engine (`build/engine.rs`). Supplied Jai bodies are runtime implementations. Compile-time execution does not run them.
- `build::step` advances a workspace when its events are read, or from `build::finish_all` for workspaces nobody intercepted. The phases call `Compiler::begin_sources`, `add_source` and `settle`, then `finish_program`; the intercepted output is written by `finish_write`.
- Never hold `shared.borrow_mut()` across `compile_sources` or a backend call. One interpreter budget (`Interp::step_budget`) bounds a whole compilation.
- `OutputBackend::write_output` gets the IR program and `BuildSettings`. Embedders that pass no backend only check workspaces.
- `Compiler::load_bootstrap` (`sema/driver.rs`) loads Preload, then, if `Options::runtime_support` is set, Runtime_Support. It passes `DEFINE_SYSTEM_ENTRY_POINT=true`, `DEFINE_INITIALIZATION=true`, `ENABLE_BACKTRACE_ON_CRASH=false` and `TEMPORARY_STORAGE_SIZE` from `Options::temporary_storage_size`.
- `context_type` (`sema/structs.rs`) builds `Context`. The intrinsics are bound in `sema/calls/intrinsics.rs`.
- New public operation: its registry entry, signature validation and handler under `build/public_api`, the typed engine call in `build/engine.rs`, a public `#compiler` declaration, and compile-time and runtime tests.
- New option: handle the key in `Workspaces::set_option` and read it in `new_compiler` or `write_output` ([build options](build-options.md)).
- New event kind: push it in `step`. Strings given to Jai go through `keep_string`.
- New plugin hook: add the field to `Metaprogram_Plugin` and call it from `build_with_plugins`. Options go through `deliver_plugin_options`.
- Tests: `plug_hooks_a_plugin_into_check` in `crates/jaic-cli/tests/cli.rs`, `crates/jaic-cli/tests/plugins.rs`.
