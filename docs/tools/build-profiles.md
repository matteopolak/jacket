# Build profiles

A build profile is a named set of compiler settings that `jacket build`, `check`, `run`, `test` and `bench` hand to jaic. `debug`, `release` and `bench` are built in, and you only write `[profile.<name>]` tables in `jacket.toml` to change them or add your own.

## Selecting one

```sh
jacket build                       # debug
jacket build --release             # --profile release
jacket run --profile lto -- args   # a [profile.lto]
jacket test --profile ci           # [profile.ci] and/or [test.profile.ci]
jacket bench                       # bench
jacket build --release --print-profile   # print the settings, build nothing
```

`build`, `check`, `run` and `test` use `debug` and `bench` uses `bench` unless you say otherwise. `--profile`, `--release` and `--print-profile` are jacket's own, read before a metaprogram's `-` or your program's `--`, and never reach jaic, whose single-dash `-profile` is something else and passes through. `--release` with a `--profile` of another name is an error, and so is a name that doesn't exist:

```
error: no profile `relase`
help: did you mean `release`?
```

## The built-in profiles

| key | `debug` | `release` | `bench` |
|---|---|---|---|
| `opt-level` | 0 | 2 | 2 |
| `runtime-checks` | true | false | false |
| `debug-info` | true | true | false |
| `strip` | false | false | false |
| `backend` | `"auto"` | `"auto"` | `"auto"` |
| `jaic-flags` | `[]` | `[]` | `[]` |

`release` is what jaic's `-o` does: O2, no runtime checks and no stack traces. `bench` starts from whatever `release` comes out as, so your `[profile.release]` table applies to benchmarks too.

## Keys

| key | type | means the same as |
|---|---|---|
| `inherits` | profile name | (custom profiles only) |
| `opt-level` | 0 to 3 | `-O<n>` |
| `runtime-checks` | bool | `false` is `-no_runtime_checks`: no bounds, null, overflow or cast checks, no stack traces |
| `debug-info` | bool | `false` is `-no_debug_info` |
| `strip` | bool | no jaic flag: `true` leaves symbols and debug information out of the linked program (`strip_symbols`); it wins over `debug-info` |
| `backend` | `"auto"`, `"llvm"`, `"direct"` | `-backend <name>`; `auto` is `direct` unoptimized and LLVM optimized |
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

A table for a built-in profile changes only the keys you write, and can't `inherit`. Your own profile starts from what it `inherits`, or from `debug`, and chains are fine while circles are an error. A `jaic-flags` list replaces the inherited one, and `[]` clears it. Names may hold letters, digits, `-` and `_`, since they become folder names. For `jacket test`, a name that only has a `[test.profile.NAME]` table builds with `debug`'s settings, and one with both uses `[profile.NAME]` for the build and `[test.profile.NAME]` for the run.

## Flags on top

A flag of yours wins over one setting, and the profile keeps its name, so `jacket build --release -O3` is `release` at opt-level 3.

| Flag | Replaces |
| --- | --- |
| `-o`, `-optimized`, `-od`, `-optimized_debug`, `-very_debug` | `opt-level` and `runtime-checks` |
| `-O0` to `-O3` | `opt-level` |
| `-no_runtime_checks` | `runtime-checks` |
| `-no_debug_info` | `debug-info` |
| `-backend` | `backend` |
| `-output_path`, `-intermediate_path` | the output folders |

For `jacket test` and `bench` these are the flags after `--`. `direct` cannot write everything, such as a sanitized build or one for another CPU. With `backend = "auto"` LLVM writes such a build, and with `backend = "direct"` it is an error.

jacket hands the profile to jaic as one `-build_settings` flag before your own flags, and you can pass that flag to `jaic` yourself (missing keys take `debug`'s values).

## Settings and workspaces

Settings reach a workspace through `apply_build_profile` from [`Extensions/Build_Profile`](../extensions/build-profile.md). A plain main file and a `+Plugin` build get them without any code. A build program that creates workspaces must call `apply_build_profile(*options)` on each one's options before `set_build_options`, as the `build.jai` that `jacket new` writes does ([build recipes](../book/build-recipes.md)).

If the settings change something and no workspace that wrote output received them, the build warns:

```text
warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
```

`-D unapplied-build-profile` makes it an error and `-A` hides it.

### Runtime checks at compile time

Compile-time code always runs with the bounds, null-pointer, cast and overflow checks and stack traces. `runtime-checks = false` changes only what is written out or run under `-interp`.

## Printing the resolved profile

`--print-profile` shows each setting, where it came from and what jaic will be given. A setting chosen by a jaic flag says `command line`, or names the profile whose `jaic-flags` held it.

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

The output folders are added when you actually build.
