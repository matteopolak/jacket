# Build profiles

A build profile is a named set of compiler settings that `jacket build`, `check`, `run`, `test` and `bench` hand to jaic as data. `debug`, `release` and `bench` are built in and never written into `jacket.toml`; `[profile.<name>]` tables change them or add more. Source: `crates/jacket-config/src/profile.rs` (settings, resolution, the `-build_profile` data), `crates/jacket/src/profile.rs` (the command-line flags) and `crates/jaic/src/build/profile.rs` (what jaic does with it).

## Selecting one

```sh
jacket build                       # debug
jacket build --release             # --profile release
jacket run --profile lto -- args   # a [profile.lto]
jacket test --profile ci           # [profile.ci] and/or [test.profile.ci]
jacket bench                       # bench
jacket build --release --print-profile   # print the settings, build nothing
```

`--profile NAME`, `--release` and `--print-profile` are jacket's own, read before the metaprogram's `-` or the program's `--`, and never reach jaic. jaic's single-dash `-profile` is a different flag and passes through. `--release` with `--profile` of another name is an error. An unknown name is an error naming the nearest one:

```
jacket: error: no profile `relase`
help: did you mean `release`?
```

Without a flag, `build`, `check`, `run` and `test` use `debug`, and `bench` uses `bench`.

## The built-in profiles

| key | `debug` | `release` | `bench` |
|---|---|---|---|
| `opt-level` | 0 | 2 | 2 |
| `runtime-checks` | true | false | false |
| `debug-info` | true | true | false |
| `backend` | `"auto"` | `"auto"` | `"auto"` |
| `jaic-flags` | `[]` | `[]` | `[]` |

`release` sets what jaic's `-o` sets (O2, no checks, no stack traces). `bench` starts from the resolved `release`, so a `[profile.release]` table reaches benchmarks too.

## Keys

| key | type | means the same as |
|---|---|---|
| `inherits` | profile name | (custom profiles only) |
| `opt-level` | 0 to 3 | `-O<n>` |
| `runtime-checks` | bool | `false` is `-no_runtime_checks`: no bounds, null, overflow or cast checks, no stack traces |
| `debug-info` | bool | `false` is `-no_debug_info` |
| `backend` | `"auto"`, `"llvm"`, `"cranelift"` | `-backend <name>`; `auto` is cranelift unoptimized, llvm optimized |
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
- A custom profile starts from `inherits`, else `debug`. Chains are allowed; a circle is an error.
- A set `jaic-flags` replaces the inherited list; `jaic-flags = []` clears it.
- Profile names may hold letters, digits, `-` and `_`. The name is the build folder's name.
- For `jacket test`, a name with only a `[test.profile.NAME]` table builds with `debug`'s settings. A name with both uses `[profile.NAME]` for the build and `[test.profile.NAME]` for the run.

## How jaic gets the profile

jacket passes the resolved profile as one `-build_profile` flag whose value is a TOML inline table, then the profile's `jaic-flags`, then the command line's own flags:

```console
$ jacket build --release
jaic main.jai -build_profile '{ name = "release", opt-level = 2, runtime-checks = false, debug-info = true, backend = "auto", jaic-flags = [], output-path = "/p/target/out/host/release", intermediate-path = "/p/target/cache/build/1f0c..." }' -output_path ...
```

Every build gets it, `debug` included, so a metaprogram can always read the profile. In a project build, `output-path` and `intermediate-path` are the folders jacket sends the build to ([output folder](output-folder.md)). A `-build_profile` among the arguments replaces jacket's. Raw `jaic` users can pass one too; keys left out have `debug`'s values, `name` is required, and `inherits` is not a key here.

What jaic does with it:

- **A program that writes output itself** gets the profile when its code is generated: the optimization level, debug information and the folders, in every setting it did not choose itself. Its bodies are lowered with every runtime check, so its compile-time code runs with them, and the checks the profile turns off are taken out of the lowered code before code generation (`ir::turn_off_checks`).
- **A metaprogram** (a top-level program that turned its output off) is never built with the profile. The workspaces it creates start from the defaults; [`Extensions/Build_Profile`](../extensions/build-profile.md)'s `apply_build_profile` gives one the profile.
- **The plugins' program** (`jaic file.jai +Plugin`) is the first workspace the plugins create, and gets the profile from the start.
- **`-check` and `-interp`** generate no code, so the top-level program takes the profile from the start, as if its settings were flags.
- **The backend** holds for the whole build, as `-backend` does.
- **A profile that reached nothing**: when the profile changes a setting (anything but an unchanged `debug`), the top-level program wrote nothing, created workspaces wrote output and no `apply_build_profile` ran, the build ends with:

  ```
  warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
  note: the metaprogram turned its own output off, so the program it builds starts from the default settings
  help: call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`
  ```

  `-D unapplied-build-profile` makes it an error; `-A` hides it.

## Precedence

Flags on the command line win, setting by setting. jaic applies this when it reads `-build_profile`, so `build_profile()` reports the result:

| the command line has | it replaces the profile's |
|---|---|
| `-o`, `-optimized`, `-od`, `-optimized_debug`, `-very_debug` | `opt-level` and `runtime-checks` |
| `-O0` to `-O3` | `opt-level` |
| `-no_runtime_checks` | `runtime-checks` |
| `-no_debug_info` | `debug-info` |
| `-backend` | `backend` |

For `jacket test` and `bench`, the flags after `--` are the command line.

## Printing the resolved profile

`--print-profile` prints every setting, where it came from, and what jaic is given:

```console
$ jacket build --profile lto --print-profile
[profile.lto]
opt-level = 3                # [profile.lto]
runtime-checks = false       # built-in release
debug-info = false           # [profile.release]
backend = "llvm"             # [profile.lto]
jaic-flags = ["-no_inline"]  # [profile.lto]
# jaic flags: -build_profile '{ name = "lto", opt-level = 3, runtime-checks = false, debug-info = false, backend = "llvm", jaic-flags = ["-no_inline"] }' -no_inline
```

The output folders are added when the build runs.

## How to change it

- **A new key:** a field on `Profile`, `Resolved` and `Data`, `KEYS`, `Resolved::layer`, `data`, `Data::to_flag` and `show` in `crates/jacket-config/src/profile.rs`; what jaic does with it in `crates/jaic/src/build/profile.rs` (`fill_unset`, `apply`), `Cli::take_build_profile` and `Extensions/Build_Profile`; a description in `docs.rs`; the `profile` entry of `editors/vscode/scripts/build.ts`, then `node scripts/build.ts schemas`. The `known_keys_match_the_structs` and `every_key_has_a_description` tests fail until each is done.
- **Which command-line flags replace a setting:** `Cli::take_build_profile` in `crates/jaic-cli-args/src/cli.rs`.
- **When the top-level program gets it:** `apply_profile_to_top_level` in `crates/jaic-cli/src/run.rs`. A new runtime check that lowering adds must be recorded for `ir::turn_off_checks` (`Builder::check_branch`, or a case in `crates/jaic/src/ir/checks_off.rs`), or a profile cannot turn it off.
- **A new built-in profile:** `BUILT_IN` and a case in `resolve_from`.
- **Where the profile is read:** `profile::take` for `build`/`check`/`run` (in `main.rs`), `profile::for_tests` for `test` and `bench`.

## Configuration

`[profile.<name>]` tables in `jacket.toml`; no environment variables. `jailsp` checks, completes and describes the tables through `jacket_config::schema` ([jacket.toml in the editor](jacket-toml-in-the-editor.md)).

## Dependencies

`jacket-config` (schema, resolution and `profile::Data`, which jaic parses too) and jaic's `-build_profile` ([tools reference](../reference/tools.md)).
