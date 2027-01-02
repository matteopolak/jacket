# Testing

For a checkout that [builds](../../building.md). The Python commands say `python3`; on Windows it is `python`.

## Which tests to run

| Change | Run |
| --- | --- |
| Any Rust crate | `just test --crate <name>` |
| The compiler | also the [sweep](#compiler-sweep) |
| The interpreter, constant folding, lowering or a code generator | also [differential testing](#differential-testing) |
| A standard library module | `jacket test --path stdlib/<module>`, natively and with `--interp` ([jacket test](../../tools/jacket-test.md)) |
| A script under `tools/` | `python3 tools/run_tests.py <folder>` |

`just test` with no argument runs all the cargo tests, doctests and `tools/run_tests.py`, and takes long. A narrowed run, `just test --crate jaic-syntax <filter>`, skips the Python tests.

A fresh checkout lacks the published test vectors and generated expectations. The root `jacket.toml` has a `[[test.setup]]` entry for each, so `jacket test` makes what the selected tests need first. The glTF sample models are fetched with `tools/conformance/gltf/fetch.py --samples`, and native libraries come from `tools/native_libs/ci_native_deps.sh full`.

The VS Code extension and `jailsp` read `jacket test --format json`, so add fields freely and announce a changed or removed one in the changelog.

## Writing Rust tests

`crates/test-support` has the shared helpers; its module docs list them. Snapshot tests use `insta`: rerun with `INSTA_UPDATE=always` to accept new output, and read the diff.

## Where a test's expectations come from

A test of what Jai or its standard library does says why that is right, and a test of Jacket's own behaviour says it is ours. The file has one comment line:

```jai
// Cites: [@jblow-2015-05-08-replacing-printf-part-3, 1:55:48], [@tsoding/markut, src/main.jai:40]
// Ours: how jaic words the diagnostic for a missing #complete case
```

`Cites:` takes the same entries as the [`Sources:` lines](../../sources/README.md); a Rust test file puts its line in the `//!` header. `tools/ci/check_test_sources.py` says which files need one, and `tests/unsourced.txt` lists the files that have none yet. A test that contradicts a public source is a bug in the test.

## Compiler test folders

| Folder | Holds |
| --- | --- |
| `tests/spec/` | One program per page of the [language spec](../../spec/), named after the page. A rule that must be rejected is `negative/<page>-<rule>.jai`, ending in `// test.mode: "check-fail"` and `// test.diagnostic_contains: "..."` |
| `tests/compiler/regressions/` | One self-checking program per fixed bug: it asserts, or exits non-zero |
| `tests/compiler/language/` | Language contract cases, listed with their mode and expected output in `manifest.json` |
| `tests/compiler/semantics/` | Sources shared by the core, command line and LLVM tests |
| `tests/corpus/negative/` | Programs that must be rejected, each with an entry in `tests/corpus/manifest.json` |
| `tests/corpus/positive/` | Programs that must run, or stop with a stated runtime error |

Directive lines at the end of a regression, `// test.KEY: JSON`, refine its case; `tools/stdlib/stdlib_test_catalog.py` lists the keys. Every diagnostic needs a test, and output must not depend on threads or hash order.

## Compiler sweep

`tools/differential/jaic_sweep.py` runs each case's program and compares the exit code, and the output where it is recorded:

```sh
just cargo build -p jaic-cli
python3 tools/differential/jaic_sweep.py --jaic target/debug/jaic corpus negative regressions examples
```

On Windows, `jaic.exe` is under `target/<triple>/debug/`. A single path runs that file. The set `upstream` runs the [upstream corpus](upstream-corpus.md), after `python3 tools/fetch_upstreams.py`. `--help` lists the options, such as `--native`, `--backend` and `--opt`.

`tools/stdlib/stdlib_runtime.py` runs the regressions in more modes (`interp`, `native`, `wasm-interp`, `wasm-native`, `check`), and `tools/stdlib/check_stdlib_suites.py` runs the standard library suites that need native setup or several targets.

A new program in `examples/` needs a row in `PROGRAMS` of `crates/jaic-cli/tests/examples.rs` and a case in `tests/corpus/examples.json`.

## Differential testing

`tools/differential/jaic_diff.py` runs each program through backends that share the front end and little else (the interpreter, both native code generators, WebAssembly) and fails when their results differ:

```sh
just cargo build --release -p jaic-cli
python3 tools/browser/build_scripting_wasm.py --release --output target/wasm
python3 tools/differential/jaic_diff.py --jaic target/release/jaic --wasm target/wasm corpus regressions
python3 tools/differential/jaic_diff.py --jaic target/release/jaic --wasm target/wasm gen:70000:3000
```

`gen:SEED:COUNT` and `features:SEED:COUNT` generate programs; use seeds no earlier run used. Reduce a difference with `jaic_reduce.py`, fix the wrong backend and keep the reduced program in `tests/corpus/positive/`. A bug that every backend shares does not show here.

Two related scripts: `jaic_rebuild.py SEED COUNT` checks that clean and cached builds of edited programs are identical, and `jaic_meta.py` compares programs with variants that must behave the same.

### Scheduled differential run

`.github/workflows/differential.yml` runs generated programs every night, with new seeds each day. Start it by hand with `gh workflow run differential.yml -f minutes=30 -f seed=4000000`. The run summary gives the command that reproduces each difference.

## Sanitizers and coverage

CI builds the test programs and the standard library's tests with AddressSanitizer and the undefined behaviour checks on Linux and macOS, unoptimized (where every value stays in memory and each access is seen) and with `-O2` (where undefined behaviour gets acted on). `jaic_sweep.py --sanitize address,undefined` runs the same sweep. AddressSanitizer roughly doubles a test's memory, so keep `--jobs` low on a small machine.

`tools/ci/stdlib_coverage.sh` compares the standard library's coverage with `tools/ci/coverage-baseline.json`, and `--record` rewrites the baseline. CI splits its test jobs by the times of an earlier complete run on main (`tools/ci/test_times.py`).

## Checking a Steam Deck build

```sh
python3 tools/deck/run.py --jacket target/debug/jacket --jaic target/debug/jaic
```

This needs Docker. It runs the engine and UI examples in a stand-in for the Deck (Valve's runtime container, gamescope at 1280x800, software Vulkan and a virtual controller) and checks their libraries, input, resizing and audio. The `Steam Deck` workflow runs it weekly. Nothing has been tried on a real Deck: the GPU driver, Steam Input, suspend and resume and battery use are unchecked.

## Standard library target check

`cargo test -p jaic-cli --test stdlib_targets` (through `just cargo`) type-checks every standard library module for every target, including code nothing calls. The first error of each failure must equal `tests/compiler/stdlib-targets.txt`. Edit that file only after confirming the restriction is real.

A second check, `--test objc_selectors`, compares the `sel_registerName` calls of the standard library with their argument counts and, on macOS, with the Objective-C runtime. Its exceptions are in `tests/compiler/objc-selectors.txt`.

## WebSocket conformance

`jacket test --path stdlib/Extensions/WebSocket` needs no external service. Interoperability with Python's `websockets` (`tests/support/conformance.jai` in the module) and the Autobahn testsuite (`python3 tools/conformance/websocket/autobahn.py`, which needs no Docker) run in the `websocket interop` workflow.

## Extension page programs

Every `jai` block of `docs/extensions/*.md` is compiled, and run where it can be, against the `text` block after it:

```sh
python3 tools/ci/check_extension_programs.py docs/extensions/hash-map.md
```

## Fuzzing

Bad input must give a diagnostic: every panic, hang, stack overflow and runaway allocation is a bug. `tools/fuzz/fuzz.py` runs every fuzzer, and its docstring lists the commands. The compiler targets need `cargo install cargo-fuzz` first. Mostly the scheduled workflows run them.

## Profiling slow tests

`tools/stdlib/profile_tests.py` ranks the cases of a `jacket test` run by time. Use release builds.
