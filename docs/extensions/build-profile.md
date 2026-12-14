# Build_Profile

`#import "Extensions/Build_Profile"` holds the build's settings (the profile that `jacket build --release` chose, or jaic's own flags) and the procedures build programs need: applying the settings, stripping symbols, adding linker arguments, building OS-aware output names, copying files next to the program and running a message loop.

This page lists the API. [Build recipes](../book/build-recipes.md) has a short example of each task, and [Build programs](../book/build-programs.md) builds one up step by step.

## Reading and applying the settings

`build_settings()` returns a `Build_Settings` with these fields:

- `profile`: the profile the settings started from, empty when only flags were given.
- `opt_level`: 0 to 3.
- `runtime_checks`, `debug_info`, `strip`, `backend`, `jaic_flags`, `output_path` and `intermediate_path`.

The command line's flags (`-O3`, `-no_debug_info`, `-output_path`) are already in place.

`apply_build_profile(*options)` writes these fields of a `Build_Options` and leaves the rest as they are:

| Setting | `Build_Options` |
| --- | --- |
| `opt_level` | `llvm_options.bitcode_optimization_setting` `.O0` to `.O3` |
| `runtime_checks = false` | `array_bounds_check`, `null_pointer_check`, `cast_bounds_check`, `arithmetic_overflow_check` `.OFF`, `stack_trace = false` |
| `runtime_checks = true` | `.ON`, `.ON`, `.FATAL`, `stack_trace = true`; `arithmetic_overflow_check` is left as it is |
| `debug_info` | `emit_debug_info` `.DEFAULT` or `.NONE` |
| `strip = true` | `strip_symbols(options)`, after `debug_info` |
| `output_path`, `intermediate_path` | the same fields, when the settings name them |

- Fields you set after the call win. Compile-time code keeps every runtime check ([why](../tools/build-profiles.md#runtime-checks-at-compile-time)).
- It reads the settings jaic holds, never the calling workspace's options.
- The backend and `jaic_flags` hold for the whole build, so it does not touch `Build_Options.backend`.

How a workspace receives the settings, and the `unapplied-build-profile` warning for one that does not, are in [build profiles](../tools/build-profiles.md#where-the-settings-go). `jacket new` writes a `build.jai` that calls `apply_build_profile`.

## Build procedures

Each procedure takes the options it works on.

| Procedure | What it does |
| --- | --- |
| `strip_symbols(*options)` | Sets `emit_debug_info = .NONE` (no PDB on Windows), plus `-Wl,-s` on Linux and `-Wl,-S -Wl,-x` on macOS |
| `add_linker_arguments(*options, args..)` | Appends to `additional_linker_arguments` |
| `output_file_name(options)` | Returns `output_executable_name` with `.exe`, `.dll` or `.lib` on Windows, `.wasm` (`.a`) for WebAssembly, and nothing elsewhere. jaic names its output by the same rule |
| `output_file(options)` | Joins `output_path` with `output_file_name` |
| `join_path(parts..)` | Joins with `/`, skipping empty parts and doubled separators |
| `copy_next_to_output(options, source, into = "")` | Copies a file or a whole folder into the output folder, creating folders. Reports an error and returns false on failure |
| `build_program(files, options, hooks = .{})` | Creates a workspace, sets `options`, adds `files` and runs `wait_for_build` |
| `wait_for_build(w, hooks = .{})` | Passes `w`'s typechecked, phase and complete messages to `Build_Hooks`, ends the interception and returns whether `w` built |

The OS the procedures look at is `options.os_target`, so a cross build gets the target's names and flags.

## Requirements

`Compiler` (`Build_Options`, messages), `Extensions/Build_Settings`, `Basic`, `String`, `File`, `File_Utilities`, jaic's `-build_settings`, and `jacket-config` (`profile::Data`).

## Changing it

- `Build_Settings`, `build_settings`, `apply_build_profile`, `strip_symbols` and `add_linker_arguments` live in `stdlib/Extensions/Build_Settings/module.jai`, which imports only `Compiler`. `stdlib/Extensions/Build_Profile/module.jai` re-exports them and holds the rest. jaic's prelude (`SETTINGS_PRELUDE`) and the `+Plugin` metaprogram import `Extensions/Build_Settings`, so a build pays only for `Compiler`; a build program can import it alone for the same reason.
- `Build_Settings` reads the settings with the `#compiler` operation `jaic_build_settings` and records a call to `apply_build_profile` with `jaic_build_settings_applied` (`crates/jaic/src/build/public_api/`: `Operation`, `slots` and `call`). The record's field names are listed in `PROFILE` in `binding.rs`; a new field goes in both places.
- A new setting needs a key in `jacket_config::profile` (see [build profiles](../tools/build-profiles.md#changing-it)), a `Build_Settings` field and a line in `apply_build_profile`. Nothing in Rust applies it.
- `output_file_name` mirrors `jaic::target::Target::output_extension`; change them together.
- The warning's bookkeeping, and turning off checks in written code, are in `crates/jaic/src/build/profile.rs`.
