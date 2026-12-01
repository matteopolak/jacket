# Build_Profile

`#import "Extensions/Build_Profile"` holds the build's settings and the procedures build programs need. The settings are the profile that `jacket build --release` chose, or jaic's own flags. The procedures apply the settings, strip symbols, add linker arguments, build OS-aware output names, copy files next to the program and run a message loop.

## The two kinds of build program

A build program that writes its own output already has the settings, because jaic applied them to its workspace. It changes its options with the module's procedures:

```jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    options := get_build_options();
    strip_symbols(*options);
    set_build_options(options);
}

main :: () {}
```

A build program that turns its own output off and compiles the program in a workspace of its own gives that workspace the settings with `apply_build_profile`:

```jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{do_output = false});
    options := get_build_options();
    apply_build_profile(*options);           // --release: O2, no runtime checks
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "game"; // set after applying: this wins
    if !build_program(.["main.jai"], options) return;
    copy_next_to_output(options, "assets");
}
```

`jacket new` writes a `build.jai` that calls `apply_build_profile`.

## Reading and applying the settings

`build_settings()` returns a `Build_Settings` with these fields:

- `profile`: the profile the settings started from. It is empty when only flags were given.
- `opt_level`: 0 to 3.
- `runtime_checks`, `debug_info` and `strip`.
- `backend` and `jaic_flags`.
- `output_path` and `intermediate_path`.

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

- Fields you set after the call win.
- It reads the settings jaic holds, never the calling workspace's options.
- The backend and `jaic_flags` hold for the whole build, so `apply_build_profile` does not touch `Build_Options.backend`.
- Compile-time code keeps every runtime check. The check fields above decide only the code that a workspace writes out.

### When the settings reach a workspace

jaic compiles a settings prelude before the main file. The prelude writes the settings into the main file's workspace before that file's compile-time code runs. A build with `debug`'s values skips the prelude, since a fresh workspace already has them.

`+Plugin`'s generated metaprogram and `Default_Metaprogram.build` call `apply_build_profile` for their target workspace. A build program calls it for the workspaces it creates.

A workspace receives the settings when its options are set from a workspace that called `apply_build_profile`. If a build's settings change something, its workspaces wrote output, and none of them received the settings, the build ends with the `unapplied-build-profile` warning. `-D unapplied-build-profile` makes it an error.

For the settings' own definition, see [build profiles](../tools/build-profiles.md#the-builds-settings). jaic gets the settings as data and applies none of them itself, so `apply_build_profile` is the one place they become `Build_Options`.

## Build procedures

Each procedure takes the options it works on, so both kinds of build program use them alike.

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

- `Build_Settings`, `build_settings`, `apply_build_profile`, `strip_symbols` and `add_linker_arguments` live in `stdlib/Extensions/Build_Settings/module.jai`, which imports only `Compiler`. `stdlib/Extensions/Build_Profile/module.jai` re-exports them and holds the rest. jaic's prelude (`SETTINGS_PRELUDE`) and the `+Plugin` metaprogram import `Extensions/Build_Settings`, so a build pays only for `Compiler`. A build program can import it alone for the same reason.
- The internal module reads the settings with the `#compiler` operation `jaic_build_settings`. It records a call to `apply_build_profile` with `jaic_build_settings_applied` (`crates/jaic/src/build/public_api/`: `Operation`, `slots` and `call`). The record's field names are listed in `PROFILE` in `binding.rs`. A new field goes in both places.
- A new setting needs a key in `jacket_config::profile` (see [build profiles](../tools/build-profiles.md#changing-it)), a `Build_Settings` field and a line in `apply_build_profile`. Nothing in Rust applies it.
- `output_file_name` mirrors `jaic_native::output_extension`. A change to one needs the other.
- The warning's bookkeeping, and turning off checks in written code, are in `crates/jaic/src/build/profile.rs`.
