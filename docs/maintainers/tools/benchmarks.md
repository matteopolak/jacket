# Benchmarks and profiling

`tools/bench/` is the maintainer harness. It times the compiler (and, with `compare`, two jaic builds head to head), the language server, the linter and the formatter. Each subcommand writes JSON and a Markdown summary to `target/bench/` (gitignored), takes the median of N runs, and can compare against an earlier run. To benchmark Jai code, use [`jacket bench`](../../tools/jacket-bench.md).

```sh
python3 tools/bench/main.py compile --compiler jaic=target/release/jaic
python3 tools/bench/main.py lsp
python3 tools/bench/main.py stress --workspace repo --seed 1
python3 tools/bench/main.py lint
python3 tools/bench/main.py fmt
python3 tools/bench/main.py compile --compare target/bench/old.json   # exit 1 on regressions
python3 tools/bench/main.py compare --baseline OLD/jaic --candidate NEW/jaic
```

Results are never committed. Keep a baseline per machine with `--out` and pass it to `--compare`. To show a platform's compile times on the wiki, run `tools/bench/wiki.py` (see its docstring).

## Measurements and subcommands

Every result has three numbers, each as median, min, max, MAD and p95: `wall` seconds, `cpu` seconds (POSIX process plus waited-for children, or the Windows Job), and `rss_mib` (peak of the largest measured process). On Linux each command is started by a small launcher (`tools/bench/rusage_launcher.c`, built with `cc` on first use), because a process forked from the harness would count the harness's own memory as its peak. The harness warms the file cache (`--warmup`, default 1) and then takes `--repeat` timed runs (default 5).

`bench.measure.run_measured` cleans its private POSIX process group on timeout, interruption and normal exit. A descendant that starts another group/session is outside that boundary: nested runners such as `jacket test` need cooperative cleanup, not just termination of their parent group. Windows uses a Job Object for descendant ownership; setup failures also close the new Job and terminate a suspended process if assignment failed.

For long runs, `run_measured(command, output=log_file)` streams stdout and stderr to an open binary file; the result keeps status and resource metrics with empty output strings. The caller owns the file.

`--compare old.json` flags a result when wall, CPU or RSS grew by more than `--threshold`, more than `--min-seconds`/`--min-mib`, and more than three MADs. A workload that worked before and fails now is a regression too. Compare runs from one machine only.

Common options: `--only A,B` (substrings of result keys), `--list`, `--timeout`, `--out`, `--markdown`.

- **`compile`**: result keys are `<workload>/<mode>/<compiler>`; modes are `check`, `build`, `optimized`, `interp`. Workloads (`tools/bench/workloads.py`) cover startup (`hello`), generated programs (`gen-2k` to `gen-300k` from `tools/bench/benchgen.py`), real projects from the [upstream corpus](upstream-corpus.md), compile-time-heavy programs in `benchmarks/compile/`, and generated-code speed in `benchmarks/runtime/`. A stage table (front end, compile-time execution, codegen, link) comes from `jaic -timings_raw`; `-profile` adds the interpreted instruction count, which is nearly deterministic.
  - **Backends and targets:** `--backends llvm,cranelift,direct` and `--targets TRIPLE,...` run each `--compiler` once per code generator and target, named `<name>.<backend>.<target>`, with `-backend` and `-target` added to its command lines. A build for a target other than this machine's is timed but not run, and its output is not compared. Each compiler that fails a workload is reported failed on its own; the others are still timed.
  - **More flags:** `--flags=-no_debug_info` (with `=`, since the value starts with `-`) adds jaic flags to every compiler's command lines, after the mode's. `--flags='-no_debug_info -threads 1'` times code generation on one thread, as one unit.
  - **Codegen rates:** for builds that write native code, the report has source lines and IR instructions per codegen second. The IR count is the `jaic-codegen-input: <functions> <instructions>` line of `-timings_raw`, everything the code generator was given, modules included; source lines count only the workload's own code.
  - **Codegen stages:** a table gives each build's `jaic-codegen-stage` lines from `-timings_raw` (see [jaic CLI](../../tools/cli.md)): building the backend's IR, optimizing, the backend's own step to an object, and the rest of each unit, each as span / summed seconds, medians over the timed runs. The JSON has them under `info.codegen_stages`.
  - **Compiler instructions:** `--count-instructions` adds one untimed run per result under `perf stat` (Linux) or `/usr/bin/time -l` (macOS) and records the compiler's retired instructions and cycles. They vary far less between runs than time.
  - Executable size is in every build result, and runtime workloads add `<workload>/run-<mode>/<compiler>`, the built program's own run. `--build-once` builds such a workload once and times only its runs (`--repeat` runs after `--warmup`), writing no compile result. A workload's `run_args` are the arguments its program runs with, in the folder it was built from.
  - The first, untimed build of each job runs with `-verbose` and notes the code generator the compiler says wrote it (`info.backend_used`), since a compiler falls back to LLVM for a build the one asked for cannot write.

```sh
python3 tools/bench/main.py compile --compiler jaic=target/release/jaic \
  --backends llvm,cranelift,direct --modes build --count-instructions --only hello/,jails/,nbody/
```
- **`lsp`**: starts a fresh server over stdio per session and times a fixed script of requests (`lsp_session.py` lists the probes). A null or empty answer is counted as `empty_answers`. `--server NAME=COMMAND` times another server.
- **`stress`**: one long, seeded editing session against `jailsp` (`cmd_stress.py`), for memory growth and high-water marks. Same seed, same session. `--workspace repo` works in a temp copy of this repository's stdlib and compiler tests; `gen-60k` and `gen-240k` use a generated program.
  - The session mixes open and close, bursts of one-character `didChange` edits, the requests the server advertises (hover, completion, definition, references, rename, highlights, symbols, tokens, hints), edits inside `#if OS == ...` blocks, files created, renamed, changed and deleted on disk (`workspace/didChangeWatchedFiles`), and idle gaps (`--idle-every`, `--idle-seconds`). `--actions open,type,query,large,...` limits the mix.
  - Requests wait for the diagnostics of the text they ask about (`--diagnostics-wait`); without them `jailsp` answers from syntax alone. An idle gap lasts `--idle-seconds` and then until memory stops moving (at most `--settle-seconds`).
  - `large` (repo workspace) opens each file over 100 KB in turn, asks about it, waits `--large-pause` seconds and usually closes it, so per-file retention shows up as growth.
  - `--minutes N` runs for that long instead of `--steps`; use 30 or more for leak hunting. A sampler reads resident and private memory every `--sample-seconds` (`procmem.py`).
  - The report has peak memory, memory after each idle gap, the slope (per minute over the run, and per idle gap after the first), and p50 and p99 latency per request kind. It exits 1 on a crash, a panic on stderr, a protocol error (cancelled and content-modified answers are counted, not failures), a request unanswered after `--timeout`, or `--max-peak` / `--max-slope` being passed. Output: `target/bench/stress.json` and the summary on stdout.
- **`lint` and `fmt`**: `jailint` and `jaifmt` on generated and repository inputs. `lint --only repo` runs the whole repository.
- **`compare`**: the fair A/B of two jaic builds (`--baseline`, `--candidate`). Generated programs of several sizes plus the corpus projects are built in check, build and optimized modes. Both builds must succeed and agree before anything is timed: a build or optimized job compares the built programs' exit codes and output, and a check job compares the compilers' output, which is what its compile-time code printed. Warm rounds alternate which binary goes first; cold rounds use fresh output folders, an empty `JAIC_CACHE_DIR` and (on macOS, if `sudo -n /usr/sbin/purge` is allowed) a purged file cache. The ratio is candidate over baseline per round, with a bootstrap 95% interval, and the verdict is only given when the interval excludes 1. Build modes also record the executable's size, instruction count and hardware counters. Results go to `playground/bench/<timestamp>/` (`summary.md`, `results.json`, `raw.csv`, `inputs.json`, `command.txt`).
  - **Same linker:** `--linker PATH` links both builds with one file, so only the compiling binary differs. Each gets it as `JAIC_LINKER`. `summary.md` and `results.json` record the linker.
- **Quiet machine** (`quiet.py`): refuses to start when the load is above `--max-load` or the CPU is throttled, unless `--force`.
- **Sandbox**: binaries and the programs they build run through `tools/bench/sandbox.py` (no network, limited reads, writes only to scratch). A compiler may read its own install: the folder its binary is in, or that folder's parent when it is a `bin/`. A built program gets only the system folders, Homebrew and the run's own folders, not the compiler's install. Compile-time code (`#run`) runs inside the compiler, so it can read the install. `--no-sandbox` turns it off; `--sandbox-read PATH` adds a readable folder.

### Windows

`compile`, `compare`, `lsp`, `stress`, `lint` and `fmt` run on Windows 10 or 11 (x64 or arm64). You need Python 3.11+, the MSVC Build Tools and jaic. Plug in, use the best-performance power mode, and exclude the benchmark folders from Defender, which is the largest noise source and cannot be detected.

```powershell
python tools\bench\main.py compile --compiler "old=C:\jacket-old\jaic.exe" --compiler "new=C:\jacket\jaic.exe" --only hello/build --repeat 1
python tools\bench\main.py compare --baseline C:\jacket-old\jaic.exe --candidate C:\jacket\jaic.exe --cold-rounds 0
```

- Runs use an AppContainer sandbox (no network, reads limited to system folders and granted paths) and a Job Object for process accounting. A binary linked without relocations cannot start in it; use `--no-sandbox`.
- Windows cannot purge its file cache, so use `--cold-rounds 0`.
- Windows numbers are not comparable with macOS or Linux numbers. Code: `winapi.py`, `winjob.py`, `winsandbox.py`.

## Regex engine shims

`tools/bench/library_compare.py` runs the library comparisons (its docstring has the commands). The HTTP server comparison is `python3 tools/bench/http_compare.py --servers jacket,hyperserve,simplehttp --rounds 10 --update-docs`; its servers take turns inside each round and its table holds ratios. Its community servers are fetched at the pinned commits by `python3 tools/fetch_upstreams.py --only rluba/hyperserve smari/jai-simplehttp _modules`. The native engines run the same workloads through C-ABI shims in `benchmarks/compare/regex/native` (Rust regex and its dense DFA, RE2, PCRE2, CTRE and Hyperscan), bound from `benches/native-<library>.jai`. `native/build.py` builds them: the Rust crates from `Cargo.lock`, and CTRE, RE2 (with Abseil), PCRE2 and Hyperscan (x86_64 only) from the releases pinned in `tools/test-data.toml`, built with cmake and linked into the shim, so a copy installed on the machine is never used. It stops and says what to install when a tool (git, cmake, pkg-config, ragel for Hyperscan) is missing. Each shim finds the same counts as Jacket or the run stops. They differ in what they match: RE2, CTRE and Hyperscan's `\w` and `\b` are ASCII, the Rust DFA has no captures or Unicode `\b`, and Hyperscan has no captures, so its `log_parse` is a match test. CTRE compiles its patterns with the C++ build, so it has no `compile_email`. The shims are our code and run outside the sandbox that holds the community sources; the Jacket-only workloads (`search_dates`, `search_greek`, `search_words`, `search_nocase`, `search_literal`, `capture_dates`) show `n/a` for every other column.

## Extending the harness

- **New compile workload:** add it to `all_workloads()` in `workloads.py` (source, category, a `Plan` per mode). Set `compare_output` when output is deterministic and `runtime` to time the executable.
- **Corpus projects with native libraries** (`native_libs=True`, such as `focus`): both harnesses set `JAIC_NATIVE_LIBS` to the built libraries, put them first on `PATH` on Windows, and copy the host's `platform_files` from the `smoke` lists of `corpus/upstreams.json` into the project, as the upstream smoke does. A missing library skips the workload with the `build_native_libs.py` command that builds it.
- **`compare` steps:** the front end, codegen and link columns come from each build's `-timings_raw` report.
- **New jaic phase:** wrap the code in `timings::time("name", ...)` in `crates/jaic-cli/src/main.rs`, add it to `JaicTimings` in `stages.py`, and update `timings_report_phases` in `crates/jaic-cli/tests/cli.rs`.
- **New LSP probe:** add a function and a `Probe` in `lsp_session.py`.
- **New stress action:** add a method to `Run` in `cmd_stress.py` and a weight in `Run.run`. Keep the model of each open document (`Doc`) in step with every edit it sends, or later positions drift.
- **New lint or fmt scenario:** add a `Scenario` in `cmd_lint.py` or `cmd_fmt.py`.
- **A new jaic flag for a mode:** add it to `JaicDialect.MODE_FLAGS` in `dialects.py`.
- **`compare` internals:** workloads in `cmd_compare.py`, noise thresholds in `quiet.py`, statistics in `pairing.py`.
- **Process ownership:** `measure.py` handles POSIX cleanup and file destinations; `winjob.py` owns Windows job lifetime. Preserve exception cleanup and caller-owned streams when extending either path; regressions are in `test_compile_cmd.py` and `test_windows.py`.
- `jaic -timings_raw` goes before a lone `-`. Seatbelt matches real paths (`/private/var/folders`).

## Profiling

- **Interpreter:** `-profile` counts calls, blocks and instructions per procedure and prints the top 40 to stderr. Counts are comparable across interpreter changes because they count IR.
- **Native:** `cargo build --profile profiling -p jaic-cli`, then `samply record --save-only --unstable-presymbolicate -o prof.json.gz -- target/profiling/jaic first.jai -check`, then `just profile-report prof.json.gz --top 30` (`--callers NAME`, `--within NAME`, `--without NAME`).
- **A native backend's cost:** `python3 tools/bench/backend_cost.py --jaic target/release/jaic` builds the examples and the fetched upstream projects that make a program, sandboxed and single-threaded, with each backend with and without debug information, and prints callgrind's instruction counts for the whole build and for the backend alone, also per IR instruction, and each linked program's `.text` bytes. `--run examples/raymarch,aoc2022-mimhufford` also runs those programs under callgrind and counts the program's own instructions. Counts, not times: they repeat exactly.
- **Compile-time code's cost:** `python3 tools/bench/comptime_cost.py --jaic target/release/jaic` checks a few small programs, examples and fetched upstream projects, sandboxed and single-threaded, and splits callgrind's instruction counts into the front end, making the interpreter's ops, running them, handing typed code to metaprograms and native calls. `--json before.json`, then `--compare before.json` shows a change; `--stdlib DIR` measures another standard library; `--functions 20` lists the costliest functions.
- **Comparing two builds:** keep the old binary, alternate both on the same workload at least five times, and compare medians and minimums (`bench compile --compiler before=... --compiler after=...`).

## Options and environment

`CARGO_TARGET_DIR` locates the default binaries; `--compiler`, `--server`, `--jailint`, `--jaifmt` override. `JACKET_OUTPUT_DIR` moves `target/bench/`. `compare` also takes `--max-load`, `--force`, `--no-purge`, `--program-runs`, `--baseline-env`/`--candidate-env`, `--linker`, `--out-dir`. The `compile-bench.yml` workflow is a manual dispatch on `macos-15` and never fails a PR.

## Requirements

Python 3.11+ (standard library only), release builds of the tools being measured, the corpus (`tools/fetch_upstreams.py`) and native libraries for the real-project workloads, node for the wasm formatter, samply for native profiles.
