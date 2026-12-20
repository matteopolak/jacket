# Fuzzing

Every panic, abort, hang, stack overflow and runaway allocation is a bug: bad input must give a diagnostic. `jaifmt` must also not change what a program means. All fuzzers are listed and run by one command:

```sh
python3 tools/fuzz/fuzz.py list                       # every target and its kind
python3 tools/fuzz/fuzz.py run check --seconds 1200 --workers 4
python3 tools/fuzz/fuzz.py build check --sanitizer address     # only build it, as the weekly job does before it fuzzes
python3 tools/fuzz/fuzz.py run Extensions/Json --seconds 300      # a stdlib module
python3 tools/fuzz/fuzz.py run typing_session                      # a seeded language-server session
python3 tools/fuzz/fuzz.py replay                     # every saved crash input
```

`run` takes `--seconds`, `--workers` (compiler targets) and `--sanitizer address`; arguments after `--` go to the underlying tool. `seed`, `cmin`, `coverage` and `matrix` serve CI; `python3 tools/fuzz/fuzz.py --help` lists them. `cargo install cargo-fuzz` first.

## Where things live

| Path | Holds |
| --- | --- |
| `tools/fuzz/fuzz.py` | the runner above |
| `tools/fuzz/` | the other fuzz Python: `seed_corpus.py` (starting corpora), `stdlib_fuzz.py` (stdlib driver), `crash_summary.py`, `coverage_summary.py`, `validate_crash_summary.py`, `check_targets.py`, `sync_targets.py`, and their tests |
| `fuzz/targets.json` | the compiler targets: input size, timeout, seed tree |
| `fuzz/coverage.json` | the coverage list: for each crate its targets, or why it has none; and the seeded session targets |
| `fuzz/stdlib/` | `targets.json` (stdlib modules and procedures left out, with reasons), `discover.jai`, `properties/<Module>.jai` |
| `fuzz/harness`, `fuzz/fuzz_targets` | one function per compiler target taking `&[u8]`, and its libFuzzer entry |
| `fuzz/regressions/<target>/`, `fuzz/regressions/stdlib/` | minimized inputs of fixed crashes, replayed on every push |
| `fuzz/seeds*`, `fuzz/jai.dict` | hand-written seed programs and the libFuzzer dictionary |
| `fuzz/corpus/<target>/`, `fuzz/artifacts/<target>/`, `fuzz/coverage/<target>/` | generated, not committed |
| `crates/jai-language-server/examples/{typing,workspace}_fuzz.rs` | the seeded session checkers |

Names: a compiler target is a snake_case name that is its harness function, its `fuzz_targets/<name>.rs` file and its `regressions/<name>/` folder. A stdlib target is the module path (`Extensions/Json`). A session target is `<what>_session`.

Property-based unit tests (`proptest` in crate tests) are ordinary tests and run with `cargo nextest`; they are not listed here. Miri's list is in [unsafe code](unsafe-code.md).

## Kinds of target

- **compiler**: cargo-fuzz (libFuzzer) targets of the `fuzz/` workspace, which has its own lockfile (after a dependency change of a shared crate, update both). Details below.
- **stdlib**: a type-driven fuzzer for every stdlib module, in [stdlib fuzzing](stdlib-fuzzing.md).
- **session**: the seeded checkers of the language server, in [typing sessions](lsp-testing.md#language-server-typing-sessions). Their libFuzzer counterparts are the `lsp_typing` and `lsp_workspace` targets.

## The coverage list

`fuzz/coverage.json` is the one list of what is fuzzed. Every crate under `crates/` has an entry that names its targets (`targets`, or `stdlib` for the stdlib driver) or says why it has none (`exempt`, with the reason). Every compiler and session target must appear in some entry. `python3 tools/fuzz/check_targets.py` runs in CI and fails on a crate with no entry, an empty reason, an unknown target name, and a target no entry lists. The same rule holds inside the stdlib: a module is fuzzed unless `fuzz/stdlib/targets.json` skips it with a reason. New fuzz coverage means a new line in these files, not a new script.

## Compiler targets

`fuzz/harness` has no libFuzzer dependency, so `cargo test` replays `fuzz/regressions/` through it without a sanitizer build. `lsp_json` also checks that the framing layer gives the same messages however its input is cut into pieces (the first two input bytes choose the piece size and body limit), and hands the session the messages the decoder gives, from the framed lines and from the raw bytes read as a stream. `program_memory` runs the interpreter's program-memory accessor ([unsafe code](unsafe-code.md)) through random loads, stores, copies, fills and atomics over a buffer and compares each with the same operation on a slice. These targets read what jacket and the interpreter take from outside:

| Target | Reads | Checks |
| --- | --- | --- |
| `jacket_dep` | gitlinks, `.gitmodules`, `git ls-remote` output, a dependency spec and a dependency's `jacket.toml`, separated by `0xff` bytes | every submodule path and every search folder a dependency adds stays inside the project or the dependency |
| `windows_imports` | a Windows import library (the first byte picks the CPU) | each DLL it names is a bare file name, and each import names one of them |
| `doc_diagnostic` | a compiler message, coloured for the docs site | the output is balanced `<span>` markup whose text is the escaped input |
| `coverage` | a `jaic -coverage` run file and `llvm-dwarfdump` line table, separated by a `0xff` byte | a test's rows are inside its block table, and each block's lines are valid |
| `codeview` | a Jai type name, as the native backend writes it into CodeView debug info | without `<` or `>` in the input, every `<` the name gains is closed, and none closes early |
| `direct_alloc` | a random function chosen by the input (the first byte picks registers per class and how the target lowers) | the `direct` backend's register allocator gives every operand the IR value it names, a value read in another block comes from a home stored in its own block, and no destroyed register is read |
| `asm_labels` | a function the input writes, in x86-64 or arm64: branches of every form to labels, filler and binds | resolving fails only for a label never bound or a branch out of reach, and otherwise every branch field decodes to its label's position with no other bit changed |
| `object_write` | the sink calls of a code generator, for an ELF, Mach-O, COFF or wasm object: functions, data, external symbols, relocations of any kind | the writer returns an error or a file that parses, with no scratch file left, the appended bytes in place and every global symbol defined |
| `deb` | a Debian package (`ar` archive) | a found `data.tar*` member lies inside the input, after the archive header |
| `dap` | a Debug Adapter Protocol client stream (framed JSON requests) | the server answers or refuses every message and ends the session without panicking |


- The runner gives each worker and the parent an equal share of three quarters of the machine's memory as libFuzzer's `-rss_limit_mb`, up to 4 GiB, so the workers together stay under the machine's memory and an over-limit input is reported as an out-of-memory finding instead of a kernel kill ("deadly signal").
- Replay one saved crash: `cargo run --release --manifest-path fuzz/harness/Cargo.toml --example replay -- check fuzz/artifacts/check/crash-*`.
- Compile-time code and `main` run in the playground sandbox. `BLOCK_BUDGET` stops loops. The interpreter uses real memory, so an input building a pointer from an integer can crash the fuzzer without a compiler bug; the compiler's own reads of program memory go through `Interp::read`/`write`.
- Corpora are built by `fuzz.py seed` and not committed. A target whose input is not source text (`"seeds": "raw"` in `targets.json`) starts from the files in `fuzz/seeds_raw/<target>/`, which `cargo test` also runs (`harness/tests/raw_seeds.rs`).
- Every fixed crash gets its minimized input in `fuzz/regressions/<target>/` and a test next to the fix.
- Span-reading code must use `SourceMap::snippet`/`try_get`; declaration spans can be `Span::NONE`.

To add a target: `pub fn <name>(data: &[u8])` in `harness/src/lib.rs`, a file in `fuzz_targets/`, an entry in `targets.json` and in an area of `coverage.json`, then `python3 tools/fuzz/sync_targets.py`. For the generator, add statement kinds in `stmt`, expressions in `expr`, declarations in `top_decl`; never generate pointers made from integers.

## CI

| Workflow | Runs |
| --- | --- |
| `ci.yml`, `fuzz-regressions` | `fuzz.py replay --kind compiler`: the saved inputs, on every push and pull request |
| `ci.yml`, `stdlib-runtime` | `fuzz.py replay --kind stdlib`: the stored stdlib cases |
| `ci.yml`, lint | `check_targets.py`: the coverage list and the stdlib opt-outs |
| `fuzz.yml` | nightly: one job per compiler target and per group of ten stdlib modules, from `fuzz.py matrix`; Sundays also minimize each corpus (`fuzz.py cmin`) |
| `fuzz-weekly.yml` | `interp`, `check`, `metaprogram` and `generated` under AddressSanitizer (`--sanitizer address`), and a coverage table of each target's corpus (`fuzz.py coverage`, summarized by `coverage_summary.py`; the full per-file report is an artifact) |

CI keeps each nightly corpus as a two-week artifact of `fuzz.yml` (`.github/actions/fuzz-corpus` restores the newest), not as a cache entry, so the corpora never use up the cache budget. The matrices come from the manifests, so a new target or stdlib module is fuzzed nightly with no workflow edit.

## Crash summaries

On a fuzz failure, `tools/fuzz/crash_summary.py` appends each retained input's identity, SHA-256, a bounded hex/text view and the replay panic and backtrace to the Actions summary. A replay build failure is a reporting failure: the inputs stay visible, no replay is attempted and the command exits 1. The summary step is `continue-on-error`, so its result stays separate from the failed fuzz step's.

`tools/fuzz/validate_crash_summary.py` compiles a small Rust harness that panics on known bytes and checks panic capture, the non-zero replay status, the bounded backtrace, the exact input bytes and the report. It is synthetic and finds no compiler bug.

```sh
python3 tools/fuzz/validate_crash_summary.py --out target/panic-summary
# Hosted, manual only; this opt-in job does not share corpus/build caches:
gh workflow run ci.yml --ref YOUR_BRANCH -f jobs=docs -F fuzz_summary=true
```

`summary.md`, `replay.json` and the hash-named input are the output; the hosted job uploads them even when the validator fails. To check that the real `failure()` scheduling works, use a disposable manual-only ref: run the validator with `--phase fuzz` in the fuzz step (expected non-zero), then `--phase summary` in the unchanged failure-gated summary step. Only the deliberate panic step may fail; summary and artifact upload must succeed. Keep this injection out of the deliverable branch.

Change the report format in `crash_summary.py`, real-process acceptance in `validate_crash_summary.py` and boundary tests in `test_crash_summary.py`.

