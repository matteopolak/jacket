# Build profiles

A build profile is a named set of compiler settings that `jacket build`, `check`, `run`, `test` and `bench` turn into jaic flags. `debug`, `release` and `bench` are built in and never written into `jacket.toml`; `[profile.<name>]` tables change them or add more. Source: `crates/jacket-config/src/profile.rs` (settings, resolution, jaic flags) and `crates/jacket/src/profile.rs` (the command-line flags).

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
| jaic flags | none | `-O2 -no_runtime_checks` | `-O2 -no_runtime_checks -no_debug_info` |

`debug` adds no flag, so `jacket build <args>` is still `jaic <args>`. `release` sets what jaic's `-o` sets (O2, no checks, no stack traces), spelled so that a `-O<n>` on the command line can replace the level alone. `bench` starts from the resolved `release`, so a `[profile.release]` table reaches benchmarks too.

## Keys

| key | type | jaic flag |
|---|---|---|
| `inherits` | profile name | (custom profiles only) |
| `opt-level` | 0 to 3 | `-O<n>` |
| `runtime-checks` | bool | `false` is `-no_runtime_checks`: no bounds, null, overflow or cast checks, no stack traces |
| `debug-info` | bool | `false` is `-no_debug_info` |
| `backend` | `"auto"`, `"llvm"`, `"cranelift"` | `-backend <name>`; `auto` adds nothing (cranelift unoptimized, llvm optimized) |
| `jaic-flags` | list of strings | added as written |

Level 0 adds no `-O` flag.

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

## Precedence

Flags on the command line win, setting by setting:

| the command line has | the profile drops |
|---|---|
| `-o`, `-optimized`, `-od`, `-optimized_debug`, `-very_debug` | its `-O<n>` and `-no_runtime_checks` |
| `-O0` to `-O3` | its `-O<n>` (checks stay as the profile says) |
| `-no_debug_info` | its `-no_debug_info` |
| `-backend` | its `-backend` |

`jaic-flags` are always added; the command line's own flags come after them. For `jacket test` and `bench`, the flags after `--` are the command line.

## Printing the resolved profile

`--print-profile` prints every setting, where it came from, and the jaic flags:

```console
$ jacket build --profile lto --print-profile
[profile.lto]
opt-level = 3                # [profile.lto]
runtime-checks = false       # built-in release
debug-info = false           # [profile.release]
backend = "llvm"             # [profile.lto]
jaic-flags = ["-no_inline"]  # [profile.lto]
# jaic flags: -O3 -no_runtime_checks -no_debug_info -backend llvm -no_inline
```

## How to change it

- **A new key:** a field on `Profile` and `Resolved`, `KEYS`, `Resolved::layer`, `flags` and `show` in `crates/jacket-config/src/profile.rs`; a description in `docs.rs`; the `profile` entry of `editors/vscode/scripts/build.ts`, then `node scripts/build.ts schemas`. The `known_keys_match_the_structs` and `every_key_has_a_description` tests fail until each is done.
- **Which command-line flags replace a setting:** `Flag::yields_to` in `flags`; `project_flags` in `crates/jacket/src/compile.rs` applies it.
- **A new built-in profile:** `BUILT_IN` and a case in `resolve_from`.
- **Where the profile is read:** `profile::take` for `build`/`check`/`run` (in `main.rs`), `profile::for_tests` for `test` and `bench`.

## Configuration

`[profile.<name>]` tables in `jacket.toml`; no environment variables. `jailsp` checks, completes and describes the tables through `jacket_config::schema` ([jacket.toml in the editor](jacket-toml-in-the-editor.md)).

## Dependencies

`jacket-config` (schema and resolution) and the jaic flags `-O<n>`, `-no_runtime_checks`, `-no_debug_info` and `-backend` ([tools reference](../reference/tools.md)).
