# Build_Profile

`Extensions/Build_Profile` is what a build program uses to apply the settings of the profile that `jacket build --release` chose (or of jaic's own flags) and to do the usual chores: stripping symbols, adding linker arguments, naming output files per OS, copying files next to the program and running the message loop. [Build recipes](../book/build-recipes.md) has a short example of each task and [Build programs](../book/build-programs.md) builds one up.

The naming procedures follow `options.os_target`, so a cross build gets the target's names:

```jai
#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";

main :: () {
    options: Build_Options;
    options.output_executable_name = "game";
    options.output_path = "out/";

    for os: Operating_System_Tag.[.LINUX, .WINDOWS] {
        options.os_target = os;
        print("% %\n", output_file_name(options), output_file(options));
    }
    print("%\n", join_path("out", "", "assets/", "tiles.png"));
}
```

```text
game out/game
game.exe out/game.exe
out/assets/tiles.png
```

## The settings

`build_settings()` returns a `Build_Settings` with `profile` (empty when only flags were given), `opt_level` from 0 to 3, `runtime_checks`, `debug_info`, `strip`, `backend`, `jaic_flags`, `output_path` and `intermediate_path`, with the command line's `-O3`, `-no_debug_info` and `-output_path` already in place. `apply_build_profile(*options)` writes the corresponding fields of a `Build_Options` and leaves the rest:

| Setting | `Build_Options` |
| --- | --- |
| `opt_level` | `llvm_options.bitcode_optimization_setting`, `.O0` to `.O3`; above 0, inlining, tail calls, loop unrolling and loop vectorization on, as `-O<n>` has them (off at 0, a new workspace's values) |
| `runtime_checks = false` | `array_bounds_check`, `null_pointer_check`, `cast_bounds_check` and `arithmetic_overflow_check` `.OFF`, `stack_trace = false` |
| `runtime_checks = true` | bounds and null checks `.ON`, cast checks `.FATAL`, `stack_trace = true`; overflow checks stay as they were |
| `debug_info` | `emit_debug_info` `.DEFAULT` or `.NONE` |
| `strip = true` | `strip_symbols(options)`, after `debug_info` |
| `output_path`, `intermediate_path` | the same, when the settings name them |

Fields you set after the call win, and compile-time code keeps every runtime check ([why](../tools/build-profiles.md#runtime-checks-at-compile-time)). The settings are the ones jaic holds, never the calling workspace's options, and since the backend and `jaic_flags` hold for the whole build, `Build_Options.backend` isn't touched. How a workspace receives settings, and the `unapplied-build-profile` warning for one that doesn't, is in [build profiles](../tools/build-profiles.md#where-the-settings-go). `jacket new` writes a `build.jai` that calls `apply_build_profile`.

## Procedures

| Procedure | What it does |
| --- | --- |
| `strip_symbols(*options)` | sets `emit_debug_info = .NONE` (no PDB on Windows) and adds `-Wl,-s` on Linux or `-Wl,-S -Wl,-x` on macOS |
| `add_linker_arguments(*options, args..)` | appends to `additional_linker_arguments` |
| `output_file_name(options)` | `output_executable_name` with `.exe`, `.dll` or `.lib` on Windows and `.wasm` (`.a`) for WebAssembly, as jaic names its output |
| `output_file(options)` | `output_path` joined to that |
| `join_path(parts..)` | joins with `/`, skipping empty parts and adding none after a part that ends in `/` or `\` |
| `copy_next_to_output(options, source, into = "")` | copies a file or folder into the output folder, creating folders, and reports an error and returns false on failure |
| `build_program(files, options, hooks = .{})` | creates a workspace, sets `options`, adds `files` and calls `wait_for_build` |
| `wait_for_build(w, hooks = .{})` | passes the workspace's import, typechecked, phase and complete messages to `Build_Hooks`, ends the interception and returns whether it built |

The module needs `Compiler`, jaic's `-build_settings` and `jacket-config`.
