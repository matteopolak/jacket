# Build profiles

So far the calculator has always been built the quick way, without optimization and with checks that stop a bad array index or a null pointer at the line responsible. That's what you want while writing it, and much less what you want to hand to somebody. A build profile is a named set of these choices.

## Debug and release

A debug build checks every index. This loop has one step too many for the array, since `0..3` includes 3:

```jai should_fail
#import "Basic";

main :: () {
    history: [3] float64;
    for i: 0..3 history[i] = 1.5;
    print("%\n", history);
}
```

The program stops at the fourth write and says where. A release build has that check removed and writes into whatever memory comes after the array, so the usual advice applies: develop and test with the checks on, and ship without them.

`jacket run` and `jacket build` use the `debug` profile, and `--release` selects `release`. The last line of the status output tells you which you got:

```console cwd=../examples/build-profiles/calc
$ jacket run
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 21 ms   17%
  prepare output           3.0 ms    2%
  codegen                   66 ms   53%  cranelift 0.134.4 · 10 threads
  link                      34 ms   28%  ld 27106.1 (Apple)
  output                 target/out/host/debug/main
✓ built debug [unoptimized] in 0.13 s
  running    target/out/host/debug/main
16
```

```console cwd=../examples/build-profiles/calc
$ jacket run --release
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 34 ms   13%
  compile-time code        0.6 ms   <1%
  prepare output           0.8 ms   <1%
  codegen                  195 ms   75%  llvm 23.1.7 · 10 threads
  link                      31 ms   12%  ld 27106.1 (Apple)
  output                 target/out/host/release/main
✓ built optimized in 0.27 s
  running    target/out/host/release/main
16
```

The release build spends longer compiling, mostly in code generation, where it switches to LLVM. Tests use `debug` unless you say otherwise, and `jacket bench` has a profile of its own, `release` without debug information. Each profile writes to a separate folder under `target/out/`, so going back and forth between them doesn't throw work away.

## Changing a profile

A `[profile.<name>]` table in `jacket.toml` adjusts a built-in profile or defines a new one. This project leaves debug information out of release builds, and adds a `fast` profile that starts from `release` and optimizes harder:

```toml
[profile.release]
debug-info = false

[profile.fast]
inherits = "release"
opt-level = 3
```

With a few layers of this it can be hard to tell what you'll end up with, so `--print-profile` resolves a profile and shows where each value came from, without building anything:

```console cwd=../examples/build-profiles/calc
$ jacket build --profile fast --print-profile
[profile.fast]
opt-level = 3           # [profile.fast]
runtime-checks = false  # built-in release
debug-info = false      # [profile.release]
strip = false           # built-in release
backend = "auto"        # built-in release
jaic-flags = []         # built-in release
# jaic flags: -build_settings 'profile = "fast", opt-level = 3, runtime-checks = false, debug-info = false, backend = "auto", jaic-flags = []'
```

A name that doesn't exist is an error with a suggestion:

```console cwd=../examples/build-profiles/calc fails
$ jacket build --profile fsat
error: no profile `fsat`
help: did you mean `fast`?
```

Flags after `--` go to the compiler and win over the profile, which is handy for a one-off such as `jacket build --release -- -O3`. The [reference](../tools/build-profiles.md#keys) lists every key.

## The output folder

Everything a build writes goes into `target/`, with programs under `target/out/` and intermediate files under `target/cache/`. `jacket clean` empties it, and can tell you first what it would remove:

```console cwd=../examples/build-profiles/calc cache
$ jacket build --release
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 26 ms   12%
  prepare output           0.8 ms   <1%
  codegen                  161 ms   74%  llvm 23.1.7 · 10 threads
  link                      29 ms   13%  ld 27106.1 (Apple)
  output                 target/out/host/release/main
✓ built optimized in 0.22 s
$ jacket clean --dry-run
❯ clean  dry run
  out        164.5 KiB  1 entry
  cache/build 0 B        1 entry
✓ would remove 164.5 KiB from target
```

The folder has a size limit, 5 GiB unless `[output] max-size` says otherwise, past which the least recently used builds are deleted. [The output folder](../tools/output-folder.md) describes the layout.

A profile can only choose compiler settings. To change the executable's name, or copy a file next to it, a project needs a [build program](build-programs.md), which receives the profile's settings and can do what it likes with them.
