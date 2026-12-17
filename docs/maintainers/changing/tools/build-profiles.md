# Changing Build profiles

Notes for changing the code behind [Build profiles](../../../tools/build-profiles.md).

- **Source:** `crates/jacket-config/src/profile.rs` holds the settings, resolution and the `-build_settings` data (`profile::Data`, which jaic parses too). `crates/jacket/src/profile.rs` holds the command-line flags. `crates/jaic/src/build/profile.rs` holds what jaic does with them. `jailsp` reads the tables through `jacket_config::schema`.
- **Checks:** `ir::turn_off_checks`, called from `profile::turn_off_checks`, removes the checks a workspace turns off.
- **A new key:** a field on `Profile`, `Resolved` and `Data`, `KEYS`, `Resolved::layer`, `data`, `Data::to_flag` and `show` in `crates/jacket-config/src/profile.rs`; the `Build_Settings` field and what `apply_build_profile` does with it in `stdlib/Extensions/Build_Profile`, the `PROFILE` field list in `crates/jaic/src/build/public_api/binding.rs` and the `build_settings` operation that fills it; a jaic flag that replaces it in `Cli::take_build_settings` and `Resolved::with_flags`; a description in `docs.rs`; the `profile` entry of `editors/vscode/scripts/build.ts`, then `node scripts/build.ts schemas`. The `known_keys_match_the_structs` and `every_key_has_a_description` tests fail until each is done.
- **Which command-line flags replace a setting:** `Cli::take_build_settings` in `crates/jaic-cli-args/src/cli.rs` (what jaic does) and `Resolved::with_flags` in `crates/jacket-config/src/profile.rs` (what jacket passes and prints); keep the two alike.
- **How the main file gets it:** the prelude (`SETTINGS_PRELUDE` in `crates/jaic/src/build/registry.rs`, added in `compile_front_end` in `crates/jaic-cli/src/run.rs` when the settings change something), the command line's folders (`requested_settings` in the same file, reported by `get_build_options` in `crates/jaic/src/build/public_api/options.rs`), `plugin_metaprogram` in `crates/jaic/src/build/plugin_program.rs` for `+Plugin`, and `execute_default_build` in `stdlib/Default_Metaprogram/default-workspace.jai` for `Default_Metaprogram`.
- **The procedures themselves** are described in [Build_Profile](../extensions/build-profile.md).
- **The warning:** `crates/jaic/src/build/profile.rs` records who called `apply_build_profile`, whose options they set and which workspaces wrote output.
- **A new built-in profile:** `BUILT_IN` and a case in `resolve_from`.
- **Where the profile is read:** `profile::take` for `build`/`check`/`run` (in `main.rs`), `profile::for_tests` for `test` and `bench`.
