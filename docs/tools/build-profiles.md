# Build profiles

A build profile is a named set of compiler settings. `jacket build`, `check`, `run`, `test` and `bench` hand it to jaic as data. The profiles `debug`, `release` and `bench` are built in and never written into `jacket.toml`. Add `[profile.<name>]` tables to change them or to add more.

## Selecting one

```sh
jacket build                       # debug
jacket build --release             # --profile release
jacket run --profile lto -- args   # a [profile.lto]
jacket test --profile ci           # [profile.ci] and/or [test.profile.ci]
jacket bench                       # bench
jacket build --release --print-profile   # print the settings, build nothing
```

`--profile NAME`, `--release` and `--print-profile` are jacket's own flags. `jacket` reads them before the metaprogram's `-` or the program's `--`, and they never reach jaic. jaic's single-dash `-profile` is a different flag and passes through.

`--release` together with `--profile` of another name is an error. An unknown name is an error that names the nearest one:

```
error: no profile `relase`
help: did you mean `release`?
```

Without a flag, `build`, `check`, `run` and `test` use `debug`, and `bench` uses `bench`.

## The built-in profiles

| key | `debug` | `release` | `bench` |
|---|---|---|---|
| `opt-level` | 0 | 2 | 2 |
| `runtime-checks` | true | false | false |
| `debug-info` | true | true | false |
| `strip` | false | false | false |
| `backend` | `"auto"` | `"auto"` | `"auto"` |
| `jaic-flags` | `[]` | `[]` | `[]` |

`release` sets what jaic's `-o` sets: O2, no checks, no stack traces. `bench` starts from the resolved `release`, so a `[profile.release]` table reaches benchmarks too.

## Keys

| key | type | means the same as |
|---|---|---|
| `inherits` | profile name | (custom profiles only) |
| `opt-level` | 0 to 3 | `-O<n>` |
| `runtime-checks` | bool | `false` is `-no_runtime_checks`: no bounds, null, overflow or cast checks, no stack traces |
| `debug-info` | bool | `false` is `-no_debug_info` |
| `strip` | bool | no jaic flag: `true` leaves symbols and debug information out of the linked program (`strip_symbols`); it wins over `debug-info` |
| `backend` | `"auto"`, `"llvm"`, `"cranelift"`, `"tpde"` | `-backend <name>`; `auto` is cranelift unoptimized, llvm optimized; `tpde` needs a jaic built with TPDE ([TPDE backend](../native/tpde-backend.md)) |
| `jaic-flags` | list of strings | passed to jaic as flags, as written |

## Overriding and defining profiles

```toml
[profile.release]
debug-info = false          # release stays at opt-level 2 with checks off

[profile.lto]
inherits = "release"        # start from release (with the table above)
opt-level = 3
backend = "llvm"
jaic-flags = ["-no_inline"]

[profile.fast-debug]        # no `inherits`: starts from debug
opt-level = 1
```

- A table for a built-in profile changes only the keys it sets. It cannot set `inherits`.
- A custom profile starts from `inherits`, else from `debug`. Chains are allowed. A circle is an error.
- A `jaic-flags` you set replaces the inherited list. `jaic-flags = []` clears it.
- Profile names may hold letters, digits, `-` and `_`. The name is the build folder's name.
- For `jacket test`, a name with only a `[test.profile.NAME]` table builds with `debug`'s settings. A name with both tables uses `[profile.NAME]` for the build and `[test.profile.NAME]` for the run.

## The build's settings

The build's settings are the profile's values with jaic's own flags on top. `jacket` passes them to jaic in this order:

1. The resolved profile, as one `-build_settings` flag whose value is a TOML inline table.
2. The profile's `jaic-flags`.
3. The command line's own flags.

```console
$ jacket build --release
jaic main.jai -build_settings 'profile = "release", opt-level = 2, runtime-checks = false, debug-info = true, backend = "auto", jaic-flags = [], output-path = "/p/target/out/host/release", intermediate-path = "/p/target/cache/build/1f0c..."' -output_path ...
```

- Every jacket build passes it, `debug` included. A `-build_settings` among the arguments replaces jacket's.
- In a project build, `output-path` and `intermediate-path` are the folders jacket sends the build to ([output folder](output-folder.md)). The output folder is named after the profile. The intermediate folder is keyed by a hash of the settings.
- Raw `jaic` users can pass `-build_settings` too. Keys left out have `debug`'s values. `profile` may be left out, and `inherits` is not a key here.
- Without `-build_settings`, jaic starts from `debug`'s values with an empty `profile` and puts its flags in. `jaic main.jai -o` has opt-level 2, no runtime checks and no profile name.

### Flags on top

The command line's flags win, setting by setting, and the profile keeps its name. `jacket build --release -- -O3` is `release` with opt-level 3. jaic applies the flags when it reads the settings, so `build_settings()` reports the result:

| the command line has | it replaces |
|---|---|
| `-o`, `-optimized`, `-od`, `-optimized_debug`, `-very_debug` | `opt-level` and `runtime-checks` |
| `-O0` to `-O3` | `opt-level` |
| `-no_runtime_checks` | `runtime-checks` |
| `-no_debug_info` | `debug-info` |
| `-backend` | `backend` |
| `-output_path`, `-intermediate_path` | `output-path`, `intermediate-path` |

For `jacket test` and `bench`, the flags after `--` are the command line. Source files, `-add`, `-run`, `+Plugin` and `-import_dir` are the build's inputs, not settings.

### Where the settings go

jaic applies none of the settings itself. They go into a workspace's `Build_Options` through one Jai procedure, `apply_build_profile` from [`Extensions/Build_Profile`](../extensions/build-profile.md). How a workspace gets them depends on how the build starts:

- **The main file.** jaic compiles a prelude before the main file, in the same workspace. The prelude's `#run` writes the settings into that workspace's options before the main file's own compile-time code runs. It uses `write_build_settings`, the procedure behind `apply_build_profile`, which does not count the workspace as one that applied them. The prelude imports only `Compiler` and `Extensions/Build_Settings`.
  - Settings that change nothing (`Data::changes_settings` is false, which is `debug`'s values) need no prelude. A plain `jaic main.jai` does not compile `Compiler` for it. The workspace starts with the default options and the command line's `-exe`, `-output_path` and `-intermediate_path` folders.
- **`+Plugin`.** jaic's generated metaprogram creates the target workspace, calls `apply_build_profile` on its options and then names the program after `-exe`.
- **`Default_Metaprogram`.** Its `build` calls `apply_build_profile` on the target workspace's options before it reads its own arguments, as `+Plugin` does.
- **A build program that writes its own output** is the main file, so its options already hold the settings. It changes them with `set_build_options_dc` or `set_build_options` and the module's procedures.
- **A build program that creates workspaces** turns its own output off. A new workspace starts from the defaults until the build program calls `apply_build_profile(*options)` on its options.
- **`-check` and `-interp`** compile the prelude too, when the settings need it, so the checked or interpreted program has the settings.
- **The backend** holds for the whole build, as `-backend` does. jaic reads it from the settings.

### Runtime checks at compile time

Compile-time code always runs with the bounds, null-pointer, cast and overflow checks and with stack traces. This covers `#run` code, build programs and the compile-time code of every workspace.

`runtime-checks = false` (and `-no_runtime_checks`, or `.OFF` in `Build_Options`) applies only to the code a workspace writes out, or runs as the program under `-interp`. Lowering keeps every check. jaic removes the ones the workspace's options turn off before the program is written.

### Settings that reached no output

A workspace receives the settings when its options are set from a workspace that called `apply_build_profile`. The main file's workspace has them from the prelude, so a build whose main file writes output never warns.

The build ends with a warning when all three hold: the settings change something (they are not just `debug`'s values), workspaces wrote output, and none of them received the settings:

```
warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
note: the workspaces that wrote output had their options set by a metaprogram that did not call `apply_build_profile`, so they built with its settings
help: call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`
```

For settings without a profile the first line reads `the build settings the command line chose reached no workspace that wrote output`. `-D unapplied-build-profile` makes it an error. `-A` hides it.

## Printing the resolved profile

`--print-profile` prints every setting, where it came from, and what jaic is given. A setting that a jaic flag chose shows `command line`, or the profile whose `jaic-flags` hold the flag:

```console
$ jacket build --profile lto --print-profile -no_debug_info
[profile.lto]
opt-level = 3                # [profile.lto]
runtime-checks = false       # built-in release
debug-info = false           # command line
strip = false                # built-in release
backend = "llvm"             # [profile.lto]
jaic-flags = ["-no_inline"]  # [profile.lto]
# jaic flags: -build_settings 'profile = "lto", opt-level = 3, runtime-checks = false, debug-info = false, backend = "llvm", jaic-flags = ["-no_inline"]' -no_inline
```

The output folders are added when the build runs.

## Where profiles are configured

Profiles are `[profile.<name>]` tables in `jacket.toml`. No environment variable sets them. `jailsp` checks, completes and describes the tables ([jacket.toml in the editor](jacket-toml-in-the-editor.md)).

## Requirements

Profiles need jaic's `-build_settings` flag ([tools reference](../reference/tools.md)).

## Changing it

- **Source:** `crates/jacket-config/src/profile.rs` holds the settings, resolution and the `-build_settings` data (`profile::Data`, which jaic parses too). `crates/jacket/src/profile.rs` holds the command-line flags. `crates/jaic/src/build/profile.rs` holds what jaic does with them. `jailsp` reads the tables through `jacket_config::schema`.
- **Checks:** `ir::turn_off_checks`, called from `profile::turn_off_checks`, removes the checks a workspace turns off.
- **A new key:** a field on `Profile`, `Resolved` and `Data`, `KEYS`, `Resolved::layer`, `data`, `Data::to_flag` and `show` in `crates/jacket-config/src/profile.rs`; the `Build_Settings` field and what `apply_build_profile` does with it in `stdlib/Extensions/Build_Profile`, the `PROFILE` field list in `crates/jaic/src/build/public_api/binding.rs` and the `build_settings` operation that fills it; a jaic flag that replaces it in `Cli::take_build_settings` and `Resolved::with_flags`; a description in `docs.rs`; the `profile` entry of `editors/vscode/scripts/build.ts`, then `node scripts/build.ts schemas`. The `known_keys_match_the_structs` and `every_key_has_a_description` tests fail until each is done.
- **Which command-line flags replace a setting:** `Cli::take_build_settings` in `crates/jaic-cli-args/src/cli.rs` (what jaic does) and `Resolved::with_flags` in `crates/jacket-config/src/profile.rs` (what jacket passes and prints); keep the two alike.
- **How the main file gets it:** the prelude (`SETTINGS_PRELUDE` in `crates/jaic/src/build/registry.rs`, added in `compile_front_end` in `crates/jaic-cli/src/run.rs` when the settings change something), the command line's folders (`requested_settings` in the same file, reported by `get_build_options` in `crates/jaic/src/build/public_api/options.rs`), `plugin_metaprogram` in `crates/jaic/src/build/plugin_program.rs` for `+Plugin`, and `execute_default_build` in `stdlib/Default_Metaprogram/default-workspace.jai` for `Default_Metaprogram`.
- **The procedures themselves** are in `stdlib/Extensions/Build_Settings/module.jai`, which imports only `Compiler` so the prelude stays cheap. `Extensions/Build_Profile` re-exports them under the same names with their documentation.
- **The warning:** `crates/jaic/src/build/profile.rs` records who called `apply_build_profile`, whose options they set and which workspaces wrote output.
- **A new built-in profile:** `BUILT_IN` and a case in `resolve_from`.
- **Where the profile is read:** `profile::take` for `build`/`check`/`run` (in `main.rs`), `profile::for_tests` for `test` and `bench`.
