# Build_Profile

`#import "Extensions/Build_Profile"` gives a metaprogram the build profile the build was started with (`jacket build --release`, `jaic -build_profile`), so the program it compiles in its own workspace builds with it.

```jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("game");
    options := get_build_options(w);
    apply_build_profile(*options);          // --release: O2, no runtime checks
    options.output_executable_name = "game"; // set after applying: this wins
    set_build_options(options, w);
    add_build_file("main.jai", w);
}
```

## How it works

- jaic gets the profile as data, not flags ([build profiles](../tools/build-profiles.md#how-jaic-gets-the-profile)). The top-level program receives it when its code is generated, and only if it writes output. A metaprogram that turned its own output off is never built with the profile; the workspaces it creates start from the defaults.
- `build_profile()` returns a `Build_Profile`: `name`, `opt_level` (0 to 3), `runtime_checks`, `debug_info`, `backend`, `jaic_flags`, and `output_path`/`intermediate_path`. The values already have the command line's own flags (`-O3`, `-no_debug_info`) in place of the settings they choose. Without a profile, `name` is empty, the folders are empty and the settings are a new workspace's defaults.
- `apply_build_profile(*options)` writes into a `Build_Options`:

  | profile | `Build_Options` |
  | --- | --- |
  | `opt_level` | `llvm_options.bitcode_optimization_setting` `.O0` to `.O3` |
  | `runtime_checks = false` | `array_bounds_check`, `null_pointer_check`, `cast_bounds_check`, `arithmetic_overflow_check` `.OFF`, `stack_trace = false` |
  | `runtime_checks = true` | `.ON`, `.ON`, `.FATAL`, `stack_trace = true`; `arithmetic_overflow_check` is left as it is |
  | `debug_info` | `emit_debug_info` `.DEFAULT` or `.NONE` |
  | `output_path`, `intermediate_path` | the same fields, when the profile names them |

  Fields set after the call win. Without a profile it changes nothing.
- The backend and `jaic_flags` hold for the whole build (jaic reads the backend from the profile the way it reads `-backend`), so `apply_build_profile` does not touch `Build_Options.backend`.
- `apply_build_profile` marks the profile as applied. A build whose profile changes a setting (any profile but an unchanged `debug`) and whose created workspaces wrote output, none of them after an `apply_build_profile`, ends with the `unapplied-build-profile` warning. `-D unapplied-build-profile` makes it an error.

`jacket new` writes a `build.jai` that calls `apply_build_profile`.

## How to change it

- The module is `stdlib/Extensions/Build_Profile/module.jai`. It reads the profile with the `#compiler` operation `jaic_build_profile` and marks it with `jaic_build_profile_applied` (`crates/jaic/src/build/public_api/`: `Operation`, `slots` and `call`). The record's field names are listed in `PROFILE` in `binding.rs`; a new field goes in both.
- A new profile setting: a key in `jacket_config::profile::Data`, a field here, a line in `apply_build_profile`, and `fill_unset` in `crates/jaic/src/build/profile.rs` for the top-level program.
- The warning is `Workspaces::unapplied_build_profile` in the same file.

## Dependencies

`Compiler` (`Build_Options`), jaic's `-build_profile`, and `jacket-config` (`profile::Data`).
