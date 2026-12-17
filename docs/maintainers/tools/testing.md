# Testing tools

Which one to run:

- `jaic_sweep` for any compiler change.
- `jaic_diff` after touching the interpreter, constant folding, lowering or the LLVM backend.
- [`jacket test`](../../tools/jacket-test.md) for stdlib module behaviour.
- `stdlib_runtime.py` for the compiler regressions.
- The `jaic-cli` target and selector checks run in `cargo test`.
- Fuzzing is mostly nightly CI.

Rust test helpers and the snapshot workflow (`INSTA_UPDATE=always`) are in [the Rust test harness](test-harness.md).

## Where a test's expectations come from

A test of what Jai or its standard library does must say why that is right, and a test of Jacket's own behaviour must say it is ours. Each test file in scope has one comment line:

```jai
// Cites: [@jblow-2015-05-08-replacing-printf-part-3, 1:55:48], [@tsoding/markut, src/main.jai:40]
// Ours: how jaic words the diagnostic for a missing #complete case
```

`Cites:` takes the same `[@key, location]` entries as the [`Sources:` lines](../../sources/README.md) of the standard library; a Rust test file puts its line in the `//!` header. The language reference already cites each rule, so a test can reuse the citations of the rule it checks. `Ours:` is for jaic's diagnostics, tools, Extensions modules and internal representations.

In scope are `tests/compiler/**/*.jai` (helpers under `modules/` and `support/` excluded), `crates/jaic/tests/*.rs` and the tests of each stdlib module outside `Extensions`. `tests/spec` is covered by the reference pages it is named after. `tests/unsourced.txt` lists the files that have neither line yet. `tools/ci/check_test_sources.py` fails for a file that has no line and is not in the list, and for a listed file that has one. A test with no public basis stays in the list; a test that contradicts a public source is a bug in the test.

## Fixture folders

- `tests/spec/` has one program per page of the [language reference](../../language/index.md), named after the page (`structs.jai` for `structs.md`). Each checks its page's rules with `assert`, in the page's order. A rule that must be rejected gets `negative/<page>-<rule>.jai` ending in `// test.mode: "check-fail"` and `// test.diagnostic_contains: "text the error must contain"`. `jaic_sweep.py regressions` runs them as cases named `spec/...`.
- `tests/compiler/language/manifest.json` lists the language-contract cases that `cargo nextest run -p jaic-cli --test integration language_contracts` runs. A row's `mode` is `interp` (exit 0, stdout equals `expected_stdout`), `check` (`-check` passes), `check_error` (`-check` fails with `expected_stderr_contains`) or `native` (built and run like `interp`). `flags` adds jaic flags; `modules/` is an import folder for every row, and a case's own `modules/` is found beside its `main.jai`.
- `tests/compiler/semantics/` holds positive sources shared by the Rust core, CLI and LLVM regressions. Cases that must fail to compile stay in the Rust harnesses.

## jaic sweep

`tools/differential/jaic_sweep.py` runs `jaic <mode> <path>` from each file's directory and compares the exit code (and stdout where recorded).

| set | source |
|---|---|
| `corpus` | `tests/corpus/manifest.json` cases with a `runtime` record |
| `negative` | `kind: negative` manifest cases: check mode, non-zero exit, recorded text in stderr |
| `regressions` | `tests/compiler/regressions/*.jai`, refined by `// test.` directive lines at the end of each file |
| `examples` | `tests/corpus/examples.json`, one folder per example in `examples/` |
| `upstream` | `corpus/upstreams.json` ([upstream corpus](upstream-corpus.md)) |
| a path | that file |

```sh
PYTHONPATH=tools python3 tools/differential/jaic_sweep.py --jaic target/debug/jaic corpus negative regressions upstream examples --timeout 900
```

Options: `--filter`, `--verbose`, `--timeout`, `--jobs`, `--memory-limit GIB` (default 3), `--native`, `--backend llvm|cranelift|tpde` (implies `--native`; prints how many builds each code generator wrote and why LLVM took over), `--opt O0..O3`, `--sanitize address,undefined` ([sanitizers](../../targets/sanitizers.md)), `--headless`, `--allow-stale`.

- The memory limit reaches `jaic` as `JAIC_MEMORY_LIMIT`; it exits 120 past it.
- The sweep refuses a `jaic` older than the compiler sources.
- CI runs `corpus negative regressions examples` in the `test` job's `diff` part, the sets `tools/dev/build_pgo.py` trains the release compiler on, so a rejected program fails there before a release build does.
- `upstream` needs `PYTHONPATH=tools python3 tools/fetch_upstreams.py` first.
- `cargo test -p jaic-cli --test integration examples::` checks every program in `examples/` for each OS its row in `PROGRAMS` lists. A new example fails until it has a row and a case in `tests/corpus/examples.json`.
- The examples' own tests (`[test] paths` in `examples/jacket.toml`) and the README's project run with `bash tools/ci/example_tests.sh`, built and interpreted, on every CI platform.

Adding cases:

- Must be rejected: `tests/corpus/negative/` plus a `kind: negative` manifest entry with `sha256` and a `negative.check` string found in the diagnostic.
- Regression: a self-checking `tests/compiler/regressions/<name>.jai` (assert or return non-zero).
- Must stop with a runtime error: `tests/corpus/positive/` with `"runtime": {"error": "<message>", "stdout": "<output before the error>"}`.
- Upstream entry point: `corpus/upstreams.json`. A case may list `setup`, `copy`, `link`, `run_after`, `files` and an `expect` record (values from the project, never from jaic's output).

Output must not depend on threads or hash order: [determinism](determinism.md). Every diagnostic needs a test: [diagnostic coverage](diagnostic-coverage.md).

## Differential testing

`tools/differential/jaic_diff.py` compares jaic with itself: each program runs through backends that share the front end and little else, and results must match.

| Backend | What runs |
| --- | --- |
| `interp` | `jaic -interp` |
| `native` / `native-O2` | `jaic -O0` / `-O2`, then the executable |
| `wasm` | the browser engine (`crates/jai-wasm`) via `jaic_diff_wasm.ts` |
| `wasm-native` | `jaic -os wasm` under node's WASI; only when named in `--backends`; needs `wasm-ld` and node 24 |

```sh
cargo build --release -p jaic-cli
PYTHONPATH=tools python3 tools/browser/build_scripting_wasm.py --release --output /tmp/wasm
PYTHONPATH=tools python3 tools/differential/jaic_diff.py --jaic target/release/jaic --wasm /tmp/wasm --jobs 3 corpus regressions
PYTHONPATH=tools python3 tools/differential/jaic_diff.py --jaic target/release/jaic --wasm /tmp/wasm --jobs 3 gen:70000:3000
```

Sets: `corpus`, `regressions`, `modules`, a file, or `gen:SEED:COUNT` (programs from `jaigen.py`, deterministic, defined behaviour only). Verdicts are `agree`, `DISAGREE`, `invalid` and `skip`; exit 1 on `DISAGREE` or `invalid`. Stdout must match exactly. A failure is compared as a fact only, not its wording. Run one heavy job at a time, and use seeds no earlier campaign used.

- Reduce a split with `jaic_reduce.py prog.jai --jaic ... --wasm ...`.
- A found case: reduce it, fix the wrong backend, keep the reduced program as a `tests/corpus/positive` case.
- It cannot find bugs all backends share, since they share a front end.
- To change it: a new backend goes in `ALL_BACKENDS` and `Runner.run`; a new set in `cases()`; `OUTPUT_VARIES` lists cases that compare status only. CI runs `corpus gen:1:40` per host; the [scheduled run](#scheduled-differential-run) covers more seeds.

### Scheduled differential run

`.github/workflows/differential.yml` runs `gen:` programs through `interp`, `native` and `native-O2` every night on Linux, and on Sundays on macOS too. Each day uses its own block of seeds, so a night checks programs no earlier night did. Start it by hand with `gh workflow run differential.yml -f minutes=30 -f seed=4000000`; an empty seed derives the block from the date.

`--time-budget SECONDS` stops `jaic_diff.py` from starting new programs after that long and reports how many it left. `--summary FILE` writes a Markdown account of the run: cases run, the seed range, and for each divergence its reproduce command (`tools/differential/jaigen.py SEED`). The job puts it in the run summary and, on a divergence, uploads the programs and `results.json`. Reduce a divergence with `jaic_reduce.py`.

The same workflow also runs the [metamorphic tests](metamorphic.md): programs changed in ways that must not change the result.

## Fuzzing

cargo-fuzz (libFuzzer). Every panic, abort, hang, stack overflow and runaway allocation is a bug: bad input must give a diagnostic. `jaifmt` must also not change what a program means.

`fuzz/` is its own Cargo workspace. `fuzz/harness` has one function per target taking `&[u8]`, plus the grammar-based generator; `cargo test` replays inputs through it. `fuzz/targets.json` is the one list of targets (length, timeout, seed tree). `lsp_json` also checks that the framing layer gives the same messages however its input is cut into pieces (the first two input bytes choose the piece size and body limit), and hands the session the messages the decoder gives, from the framed lines and from the raw bytes read as a stream. `program_memory` runs the interpreter's program-memory accessor ([unsafe code](unsafe-code.md)) through random loads, stores, copies, fills and atomics over a buffer and compares each with the same operation on a slice. Targets: `lexer`, `parser`, `check`, `interp`, `generated`, `lsp`, `lsp_json`, `lsp_edits`, `lsp_typing`, `lsp_workspace`, `jaifmt`, `jailint_fix`, `jacket_config`, `metaprogram`, `program_memory`, and these for what jacket and the interpreter read from outside:

| Target | Reads | Checks |
| --- | --- | --- |
| `jacket_dep` | gitlinks, `.gitmodules`, `git ls-remote` output, a dependency spec and a dependency's `jacket.toml`, separated by `0xff` bytes | every submodule path and every search folder a dependency adds stays inside the project or the dependency |
| `windows_imports` | a Windows import library (the first byte picks the CPU) | each DLL it names is a bare file name, and each import names one of them |
| `doc_diagnostic` | a compiler message, coloured for the docs site | the output is balanced `<span>` markup whose text is the escaped input |
| `coverage` | a `jaic -coverage` run file and `llvm-dwarfdump` line table, separated by a `0xff` byte | a test's rows are inside its block table, and each block's lines are valid |
| `codeview` | a Jai type name, as the native backend writes it into CodeView debug info | without `<` or `>` in the input, every `<` the name gains is closed, and none closes early |
| `deb` | a Debian package (`ar` archive) | a found `data.tar*` member lies inside the input, after the archive header |

```sh
cargo install cargo-fuzz
fuzz/run.sh check 1200 4        # target, seconds, workers
cargo run --release --manifest-path fuzz/harness/Cargo.toml --example replay -- check fuzz/artifacts/check/crash-*
```

- `run.sh` gives each worker and the parent an equal share of three quarters of the machine's memory as libFuzzer's `-rss_limit_mb`, up to 4 GiB, so the workers together stay under the machine's memory and an over-limit input is reported as an out-of-memory finding instead of a kernel kill ("deadly signal").
- Compile-time code and `main` run in the playground sandbox. `BLOCK_BUDGET` stops loops. The interpreter uses real memory, so an input building a pointer from an integer can crash the fuzzer without a compiler bug; the compiler's own reads of program memory go through `Interp::read`/`write`.
- Corpora are built by `fuzz/seed_corpus.py` and not committed; CI keeps each nightly corpus as a two-week artifact of `fuzz.yml` (`.github/actions/fuzz-corpus` restores the newest), not as a cache entry, so the corpora never use up the cache budget. A target whose input is not source text (`"seeds": "raw"` in `targets.json`) starts from the files in `fuzz/seeds_raw/<target>/`, which `cargo test` also runs (`harness/tests/raw_seeds.rs`).
- Every fixed crash gets its minimized input in `fuzz/regressions/<target>/` and a test next to the fix.
- CI: `fuzz-regressions` in `ci.yml` replays the saved inputs; `fuzz.yml` fuzzes nightly, one job per target.
- `fuzz-weekly.yml` fuzzes `interp`, `check`, `metaprogram` and `generated` under AddressSanitizer, and writes a coverage table of each target's corpus to the run summary (`tools/fuzz/coverage_summary.py`; the full per-file report is an artifact). Locally: `FUZZ_SANITIZER=address fuzz/run.sh interp 300`.
- The fuzz workspace has its own lockfile. After a dependency change of a shared crate, update both.
- Span-reading code must use `SourceMap::snippet`/`try_get`; declaration spans can be `Span::NONE`.

To add a target: `pub fn <name>(data: &[u8])` in `harness/src/lib.rs`, a file in `fuzz_targets/`, an entry in `targets.json`, then `PYTHONPATH=tools python3 tools/fuzz/sync_targets.py`. For the generator, add statement kinds in `stmt`, expressions in `expr`, declarations in `top_decl`; never generate pointers made from integers. Stdlib procedures are fuzzed separately: [stdlib fuzzing](stdlib-fuzzing.md).

## Stdlib runtime tests

Stdlib tests run under [`jacket test`](../../tools/jacket-test.md) (every folder under `[test] paths` in `jacket.toml`): natively, interpreted, at `-O2`, as WebAssembly on Linux x64 (`tools/ci/stdlib_jacket_test.sh`) and under sanitizers (`stdlib_jacket_sanitize.sh`). Put a module's tests in its `tests/` directory.

`tools/stdlib/stdlib_runtime.py` runs the compiler regressions in `tests/compiler/regressions/` in modes `interp`, `native`, `wasm-interp`, `wasm-native` and `check`. Each top-level `*.jai` is a case that must build and exit 0. Directive lines at the end of a file, `// test.KEY: JSON`, refine its case (expected output, platform, unsupported modes; the keys are listed in `tools/stdlib/stdlib_test_catalog.py`). A file in a sub-directory is a case only when it has directives, named by its path (`negative/private-name`). They sit at the end so the program's line numbers stay put; `interpreter_only: true` marks a metaprogram that works at compile time. The `check` mode runs `-check -no_dce`, checking code nothing calls; `uses_dead_code_elimination: true` drops `-no_dce` for a case that leaves uncalled code broken on purpose. The checked-operand metadata regression is also covered by `crates/jaic-cli/tests/code_roundtrips.rs`, which compiles and runs it at native O0/O2.

```sh
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py
PYTHONPATH=tools python3 tools/stdlib/stdlib_runtime.py --jaic target/release/jaic --modes interp,native
PYTHONPATH=tools python3 tools/stdlib/check_stdlib_suites.py --jaic target/release/jaic --stdlib stdlib
```

On Windows the generator's tests also need libclang beside the libraries: `python tools/ci/package_bindings_helpers.py --platform windows-x64 --llvm-prefix <LLVM> --out target/native-libs/windows-x64`.

The CI jobs run these with a release build of `jaic` and `jacket`, Windows included: the interpreter runs the tests' programs and is much slower in a debug build, so a slow Windows test usually means the wrong build.

`check_stdlib_suites.py` runs the module drivers that need native setup or target matrices; `--suite`, `--exclude` and `--jobs` select and parallelize. `GROUPS` keeps suites with shared mutable resources together. Tooling rebuilds and reconfigures the private native-tool package while bindings snapshots and executes it, so they run consecutively in one group. Portable/platform and audio/window keep their independent groups. When adding a suite, group it with existing readers/writers of the same package, scratch directory or device; `--jobs` limits concurrent groups.

## Profiling the tests

`tools/stdlib/profile_tests.py` runs `jacket test --format json` and ranks the cases by wall time, with totals by kind and module:

```sh
PYTHONPATH=tools python3 tools/stdlib/profile_tests.py --jacket target/release/jacket --top 30 --split 40 --json times.json
PYTHONPATH=tools python3 tools/stdlib/profile_tests.py --from times.json --top 50
PYTHONPATH=tools python3 tools/stdlib/profile_tests.py --path stdlib/Extensions/Json --interp
```

Arguments the tool does not know go to `jacket test`. A full run uses every core, so its case times include waiting for a CPU. `--split N` builds the N slowest golden and compile-fail cases one at a time with `jaic -timings_raw` and runs them, giving front end, codegen, link and run seconds and the function the backend took longest on (`jaic-slow-function:`). A case whose time is mostly codegen, with one function of tens of thousands of instructions, is a generated function that has grown too large: split it into procedures. Use release builds and keep cargo builds off the machine while it runs.


## Stdlib target check

Type-checks every stdlib module for every target, including code nothing calls (dead-code elimination would hide a type error in `#if OS == .MACOS` code). It runs `jaic -check -no_dce -os <os> -cpu <cpu>` for linux, macos, windows and android on x64 and arm64, and wasm. The first error of each failure must equal `tests/compiler/stdlib-targets.txt` exactly.

```sh
cargo test -p jaic-cli --test stdlib_targets
```

Edit the list only after confirming the restriction is real (`skip Module`, `Module target: file: first error`). A platform-only module should stop on the wrong target with an `#assert`. A new target extends `TARGETS` in the test.

The same CI step also runs `jacket test --check-only --os <os>` for linux, macos, windows and wasm, which type-checks every test and doc example for each target ([Checking examples for another OS](../../tools/jacket-test.md#checking-examples-for-another-os)).

## Objective-C selector check

Selectors are strings, so a typo type-checks and fails at run time. `cargo test -p jaic-cli --test objc_selectors` reads literal `sel_registerName` calls: the argument count must equal the number of `:` (every host), and on macOS the method must exist (checked via the Objective-C runtime against `tests/compiler/objc-selectors.txt`). Pass selectors as literals. If a method only exists on newer macOS, list it in that file with the reason `since macOS <version>`: hosts older than that version must lack it, and that version and newer ones must have it.

## Crash summary

On a fuzz failure, `tools/fuzz/crash_summary.py` appends each retained input's identity, SHA-256, a bounded hex/text view and the replay panic and backtrace to the Actions summary. A replay build failure is a reporting failure: the inputs stay visible, no replay is attempted and the command exits 1. The summary step is `continue-on-error`, so its result stays separate from the failed fuzz step's.

`tools/fuzz/validate_crash_summary.py` compiles a small Rust harness that panics on known bytes and checks panic capture, the non-zero replay status, the bounded backtrace, the exact input bytes and the report. It is synthetic and finds no compiler bug.

```sh
PYTHONPATH=tools python3 tools/fuzz/validate_crash_summary.py --out target/panic-summary
# Hosted, manual only; this opt-in job does not share corpus/build caches:
gh workflow run ci.yml --ref YOUR_BRANCH -f jobs=docs -F fuzz_summary=true
```

`summary.md`, `replay.json` and the hash-named input are the output; the hosted job uploads them even when the validator fails. To check that the real `failure()` scheduling works, use a disposable manual-only ref: run the validator with `--phase fuzz` in the fuzz step (expected non-zero), then `--phase summary` in the unchanged failure-gated summary step. Only the deliberate panic step may fail; summary and artifact upload must succeed. Keep this injection out of the deliverable branch.

Change the report format in `crash_summary.py`, real-process acceptance in `validate_crash_summary.py` and boundary tests in `test_crash_summary.py`.

## Rust tests that run only by hand

Three `#[ignore]` tests are tools, not checks, and CI never runs them:

- `corpus::corpus_sweep` (`crates/jaic/tests/corpus.rs`) lexes or parses whole corpora and reports the files that fail. The upstream corpus is untrusted, so point it at one only inside the `tools/bench` sandbox.

  ```sh
  JAIC_CORPUS_ROOT=$PWD JAIC_CORPUS_STAGE=parse cargo test -p jaic --test integration corpus:: -- --ignored --nocapture
  ```

- `ide_facts_golden::sweep` writes the IDE-facts digest of every example and regression program to `JAIC_DIGEST_DIR`, to compare two builds with `diff -r` ([IDE facts](../compiler/ide-facts.md)).
- `ide_facts_golden::replace_body_latency` times body replacement for the program `JAIC_REPLACE_BENCH` names.
