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
| `backend` | `"auto"`, `"llvm"`, `"cranelift"`, `"direct"` | `-backend <name>`; `auto` is direct unoptimized ([what it leaves to LLVM](#what-direct-leaves-to-llvm)), llvm optimized |
| `jaic-flags` | list of strings | passed to jaic as flags, as written |

## What `direct` leaves to LLVM

`direct` checks the options, the target and the program before it makes any code. When one of the rules below holds, a build that names `direct` (`-backend direct`, a profile's `backend = "direct"`) fails with `direct does not support ...`. A build that only has it as the default (`-unoptimized_backend direct`, unoptimized WebAssembly) is written whole by LLVM, and the backend line says why. Nothing else sends a build to LLVM: a fault found while code is being made stops the build.

| Rule | When |
| --- | --- |
| `optimization` | the build is optimized (`-o`, `-od`, `-O1` and above) |
| `sanitizers` | `-sanitize` or `-coverage` |
| `emit-ir` | `-emit_ir` |
| `cpu-features` | `-cpu` or target features are set |
| `llvm-output` | `output_llvm_ir` or `output_bitcode` is set |
| `llvm-passes` | `-dev_o0_passes` |
| `frame-pointers` | `enable_frame_pointers = false` |
| `machine-level` | `machine_code_optimization_setting` asks for optimization |
| `target` | the target is not x86-64 or arm64 (Linux, Android, macOS, Windows), or WebAssembly |
| `module-asm` | `jaic-direct` as a library only: `jaic` assembles `@Module_Asm` with LLVM's assembler into an object beside `direct`'s |
| `wide-float` | a `float16`, `float128` or `long double` operation the program has no soft-numbers procedure for |
| `wide-int` | 128-bit division or float conversion with neither `Runtime_Support` nor a runtime library routine (Windows, Android), and any of them in hand-built IR on WebAssembly |
| `llvm-intrinsic` | an `llvm.*` procedure `jaic` does not know |
| `argument-alignment` | a struct aligned above 16 bytes passed to or from C by value as an argument, on x86-64 and arm64 |
| `frame-size` | a procedure whose locals take 1 GiB of stack or more on x86-64, or 15 MiB or more on arm64 |
| `section` | `@Section` on a procedure, on x86-64 and arm64 |
| `wasm-fibers` | fibers on WebAssembly |
| `wasm-cycle-counter` | the cycle counter on WebAssembly |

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

## How the settings reach a build

`jacket` passes three things in order: the resolved profile as one `-build_settings` flag holding a TOML inline table, then the profile's `jaic-flags`, then your own flags.

```console
$ jacket build --release
jaic main.jai -build_settings 'profile = "release", opt-level = 2, runtime-checks = false, debug-info = true, backend = "auto", jaic-flags = [], output-path = "/p/target/out/host/release", intermediate-path = "/p/target/cache/build/1f0c..."' -output_path ...
```

Every jacket build does this, `debug` included, and a `-build_settings` of your own replaces jacket's. In a project the `output-path` and `intermediate-path` are jacket's [output folder](output-folder.md), the output one named for the profile and the intermediate one for a hash of the settings. You can pass `-build_settings` to `jaic` yourself: missing keys take `debug`'s values, `profile` is optional and there's no `inherits`. Without the flag, jaic starts from `debug` with an empty profile name and applies its flags, so `jaic main.jai -o` is opt-level 2 with no runtime checks.

### Flags on top

Your flags win one setting at a time and the profile keeps its name, so `jacket build --release -O3` is `release` at opt-level 3, and `build_settings()` reports it that way.

| the command line has | it replaces |
|---|---|
| `-o`, `-optimized`, `-od`, `-optimized_debug`, `-very_debug` | `opt-level` and `runtime-checks` |
| `-O0` to `-O3` | `opt-level` |
| `-no_runtime_checks` | `runtime-checks` |
| `-no_debug_info` | `debug-info` |
| `-backend` | `backend` |
| `-output_path`, `-intermediate_path` | `output-path`, `intermediate-path` |

For `jacket test` and `bench` the command line's flags are those after `--`. Source files, `-add`, `-run`, `+Plugin` and `-import_dir` are inputs to the build rather than settings.

### Where the settings go

jaic doesn't apply the settings by itself. A Jai procedure, `apply_build_profile` from [`Extensions/Build_Profile`](../extensions/build-profile.md), puts them into a workspace's `Build_Options` ([build recipes](../book/build-recipes.md) shows it in use), and who calls it depends on how the build starts.

For a plain main file, jaic compiles a prelude first in the same workspace, whose `#run` writes the settings before any of your compile-time code runs. It uses `write_build_settings`, which `apply_build_profile` is built on but which doesn't count as having applied them, and it imports only `Compiler` and `Extensions/Build_Settings`. When the settings change nothing, as with `debug` (`Data::changes_settings` is false), there's no prelude at all, so `jaic main.jai` doesn't even compile `Compiler`, and the workspace starts from the default options plus your `-exe`, `-output_path` and `-intermediate_path`. `-check` and `-interp` compile the prelude when the settings need it, so what's checked or interpreted sees them.

With `+Plugin`, jaic's generated metaprogram creates the target workspace and calls `apply_build_profile` on its options before naming the program after `-exe`, and `Default_Metaprogram`'s `build` does the same before reading its arguments. A build program that writes its own output is the main file, so its options already hold the settings and it adjusts them with `set_build_options_dc` or `set_build_options`. One that creates workspaces turns its own output off, and each new workspace starts from the defaults until you call `apply_build_profile(*options)` on its options. The backend, unlike the rest, holds for the whole build, as `-backend` does.

### Runtime checks at compile time

Compile-time code always runs with the bounds, null-pointer, cast and overflow checks and with stack traces, whether it's a `#run`, a build program or another workspace's. `runtime-checks = false` (or `-no_runtime_checks`, or `.OFF` in `Build_Options`) affects only the code a workspace writes out or runs under `-interp`, and jaic removes those checks just before the program is written.

### Settings that reached no output

If the settings change something, workspaces wrote output and none of them ever received the settings, the build ends with a warning. A build whose main file writes output never does, since the prelude gave it the settings.

```
warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
note: the workspaces that wrote output had their options set by a metaprogram that did not call `apply_build_profile`, so they built with its settings
help: call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`
```

Settings chosen by flags rather than a profile read `the build settings the command line chose reached no workspace that wrote output`. `-D unapplied-build-profile` makes it an error and `-A` hides it.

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

The output folders are added when you actually build. No environment variable configures profiles, `jailsp` checks and completes their tables ([jacket.toml in the editor](../editors/jacket-toml-in-the-editor.md)), and they rely on jaic's `-build_settings` flag ([tools reference](../reference/tools.md)).
