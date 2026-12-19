# Build profiles

Every program in this book has been built the same way: quickly, unoptimized, with checks that stop a bad array index or a null pointer at the line that caused it. That is what you want while writing code. A program you ship wants the opposite: optimized, with the checks gone. A build profile is a named set of those choices, and `jacket` turns it into compiler flags.

## Debug builds

Here is a loop that writes one element too many:

```jai should_fail
#import "Basic";

main :: () {
    counts: [5] int;
    for i: 0..5 counts[i] = i * i;
    print("%\n", counts);
}
```

`0..5` includes 5, and `counts` has room for indices 0 to 4. A debug build checks every index, so the program stops at the bad write with its line, instead of writing past the array into whatever memory comes next. Change the range to `0..4` and it prints the squares.

## Debug and release

`jacket run` builds with the `debug` profile. `--release` picks `release`. The status line says which one you got:

```console cwd=../examples/build-profiles/primes
$ jacket run
> primes  aarch64-apple-darwin . jaic 0.47.0
  toolchain          custom stdlib, development build
  front end            524 ms   88%
  compile-time code    1.5 ms   <1%
  prepare output       4.1 ms    1%
  codegen               33 ms    5%  cranelift 0.134.4 . 10 threads
  link                  36 ms    6%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/main
+ built debug [unoptimized] in 0.60 s
  running    target/out/host/debug/main
2262 primes below 20000
```

```console cwd=../examples/build-profiles/primes
$ jacket run --release
> primes  aarch64-apple-darwin . jaic 0.47.0
  toolchain          custom stdlib, development build
  front end            482 ms   38%
  compile-time code    3.0 ms   <1%
  codegen              703 ms   56%  llvm 23.1.6 . 10 threads
  link                  67 ms    5%  /usr/bin/cc 21.0.0
  output             target/out/host/release/main
+ built optimized in 1.26 s
  running    target/out/host/release/main
2262 primes below 20000
```

The release build took longer to compile and runs faster. It also has no bounds checks, so the bug from the last section would go unnoticed in it. Test with debug builds and ship release ones. `jacket test` uses `debug` and `jacket bench` uses a `bench` profile, which is `release` without debug information.

Each profile builds into its own folder under `target/out/`, so switching between them never rebuilds the other.

## Changing a profile

A `[profile.<name>]` table in `jacket.toml` changes a built-in profile or defines a new one. This project turns off debug information in release builds and adds a `fast` profile on top:

```toml
[profile.release]
debug-info = false

[profile.fast]
inherits = "release"
opt-level = 3
```

`--print-profile` shows what a profile resolves to and where each setting came from, and builds nothing:

```console cwd=../examples/build-profiles/primes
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

A misspelled name is an error that suggests the nearest one:

```console cwd=../examples/build-profiles/primes
$ jacket build --profile fsat
error: no profile `fsat`
help: did you mean `fast`?
```

The [build profiles reference](../tools/build-profiles.md) lists every key, including `backend` and `jaic-flags`, and the `[test.profile.*]` tables that change a profile for tests only.

## The output folder

Builds write into `target/`: programs to `target/out/<platform>/<profile>/` and intermediate files to `target/cache/`. `jacket clean` removes them. With `--dry-run` it shows what it would remove:

```console cwd=../examples/build-profiles/primes cache
$ jacket build --release
> primes  aarch64-apple-darwin . jaic 0.47.0
  toolchain          custom stdlib, development build
  front end            512 ms   41%
  compile-time code    2.0 ms   <1%
  prepare output       0.7 ms   <1%
  codegen              675 ms   54%  llvm 23.1.6 . 10 threads
  link                  49 ms    4%  /usr/bin/cc 21.0.0
  output             target/out/host/release/main
+ built optimized in 1.24 s
$ jacket clean --dry-run
> clean  dry run
  out        104.2 KiB  1 entry
  cache/build 0 B        1 entry
+ would remove 104.2 KiB from target
```

`[output] max-size` caps the cache, so an old checkout doesn't fill the disk. [The output folder](../tools/output-folder.md) has the details.

A profile chooses compiler flags. A program that needs more control over its own build, such as a different executable name or a file copied next to it, writes a build program, the subject of [Build programs](build-programs.md). [Build recipes](build-recipes.md) shows the common ones.
