# Changing Build_Profile

Notes for changing the code behind [Build_Profile](../../../extensions/build-profile.md).

- `Build_Settings`, `build_settings`, `apply_build_profile`, `strip_symbols` and `add_linker_arguments` live in `stdlib/Extensions/Build_Settings/module.jai`, which imports only `Compiler`. `stdlib/Extensions/Build_Profile/module.jai` re-exports them and holds the rest. jaic's prelude (`SETTINGS_PRELUDE`) and the `+Plugin` metaprogram import `Extensions/Build_Settings`, so a build pays only for `Compiler`; a build program can import it alone for the same reason.
- `Build_Settings` reads the settings with the `#compiler` operation `jaic_build_settings` and records a call to `apply_build_profile` with `jaic_build_settings_applied` (`crates/jaic/src/build/public_api/`: `Operation`, `slots` and `call`). The record's field names are listed in `PROFILE` in `binding.rs`; a new field goes in both places.
- A new setting needs a key in `jacket_config::profile` (see [build profiles](../tools/build-profiles.md)), a `Build_Settings` field and a line in `apply_build_profile`. Nothing in Rust applies it.
- `output_file_name` mirrors `jaic::target::Target::output_extension`; change them together.
- The warning's bookkeeping, and turning off checks in written code, are in `crates/jaic/src/build/profile.rs`.
