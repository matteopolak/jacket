# Benchmarks and profiling

`tools/bench/` is the maintainer harness. It times the compiler (and, with `compare`, two compiler builds head to head), the language server, the linter and the formatter. Each subcommand writes JSON and a Markdown summary to `target/bench/` (gitignored), takes the median of N runs, and can compare against an earlier run. To benchmark Jai code, use [`jacket bench`](jacket-bench.md).

```sh
PYTHONPATH=tools python3 tools/bench/main.py compile --compiler jaic=target/release/jaic
PYTHONPATH=tools python3 tools/bench/main.py lsp
PYTHONPATH=tools python3 tools/bench/main.py stress --workspace repo --seed 1
PYTHONPATH=tools python3 tools/bench/main.py lint
PYTHONPATH=tools python3 tools/bench/main.py fmt
PYTHONPATH=tools python3 tools/bench/main.py compile --compare target/bench/old.json   # exit 1 on regressions
PYTHONPATH=tools python3 tools/bench/main.py compare --baseline OLD/jaic --candidate NEW/jaic
```

Results are never committed. Keep a baseline per machine with `--out` and pass it to `--compare`.

## Measurements and subcommands

Every result has three numbers, each as median, min, max, MAD and p95: `wall` seconds, `cpu` seconds (POSIX process plus waited-for children, or the Windows Job), and `rss_mib` (peak of the largest measured process). The harness warms the file cache (`--warmup`, default 1) and then takes `--repeat` timed runs (default 5).

`bench.measure.run_measured` cleans its private POSIX process group on timeout, interruption and normal exit. A descendant that starts another group/session is outside that boundary: nested runners such as `jacket test` need cooperative cleanup, not just termination of their parent group. Windows uses a Job Object for descendant ownership; setup failures also close the new Job and terminate a suspended process if assignment failed.

For long runs, `run_measured(command, output=log_file)` streams stdout and stderr to an open binary file; the result keeps status and resource metrics with empty output strings. The caller owns the file.

`--compare old.json` flags a result when wall, CPU or RSS grew by more than `--threshold`, more than `--min-seconds`/`--min-mib`, and more than three MADs. A workload that worked before and fails now is a regression too. Compare runs from one machine only.

Common options: `--only A,B` (substrings of result keys), `--list`, `--timeout`, `--out`, `--markdown`.

- **`compile`**: result keys are `<workload>/<mode>/<compiler>`; modes are `check`, `build`, `optimized`, `interp`. Workloads (`tools/bench/workloads.py`) cover startup (`hello`), generated programs (`gen-2k` to `gen-60k` from `tools/benchgen.py`), real projects from the [upstream corpus](upstream-corpus.md), compile-time-heavy programs in `benchmarks/compile/`, and generated-code speed in `benchmarks/runtime/`. A stage table (front end, compile-time execution, codegen, link) comes from `jaic -timings`; `-profile` adds the interpreted instruction count, which is nearly deterministic.
- **`lsp`**: starts a fresh server over stdio per session and times a fixed script of requests (`lsp_session.py` lists the probes). A null or empty answer is counted as `empty_answers`. `--server NAME=COMMAND` times another server.
- **`stress`**: one long, seeded editing session against `jailsp` (`cmd_stress.py`), for memory growth and high-water marks. Same seed, same session. `--workspace repo` works in a temp copy of this repository's stdlib and compiler tests; `gen-60k` and `gen-240k` use a generated program.
  - The session mixes open and close, bursts of one-character `didChange` edits, the requests the server advertises (hover, completion, definition, references, rename, highlights, symbols, tokens, hints), edits inside `#if OS == ...` blocks, files created, renamed, changed and deleted on disk (`workspace/didChangeWatchedFiles`), and idle gaps (`--idle-every`, `--idle-seconds`). `--actions open,type,query,large,...` limits the mix.
  - Requests wait for the diagnostics of the text they ask about (`--diagnostics-wait`); without them `jailsp` answers from syntax alone. An idle gap lasts `--idle-seconds` and then until memory stops moving (at most `--settle-seconds`).
  - `large` (repo workspace) opens each file over 100 KB in turn, asks about it, waits `--large-pause` seconds and usually closes it, so per-file retention shows up as growth.
  - `--minutes N` runs for that long instead of `--steps`; use 30 or more for leak hunting. A sampler reads resident and private memory every `--sample-seconds` (`procmem.py`).
  - The report has peak memory, memory after each idle gap, the slope (per minute over the run, and per idle gap after the first), and p50 and p99 latency per request kind. It exits 1 on a crash, a panic on stderr, a protocol error (cancelled and content-modified answers are counted, not failures), a request unanswered after `--timeout`, or `--max-peak` / `--max-slope` being passed. Output: `target/bench/stress.json` and the summary on stdout.
- **`lint` and `fmt`**: `jailint` and `jaifmt` on generated and repository inputs. `lint --only repo` runs the whole repository.
- **`probe`**: runs files under `jaic` and a reference compiler (`--reference` or `$JAI_REFERENCE`) in a sandbox and diffs the outcome. Output is for reading; do not commit it.
- **`compare`**: the fair A/B of two binaries. Generated programs of several sizes plus the corpus projects are built in check, build and optimized modes. Both binaries must succeed and agree before anything is timed: a build or optimized job compares the built programs' exit codes and output, and a check job compares the compilers' output, which is what its compile-time code printed. Warm rounds alternate which binary goes first; cold rounds use fresh output folders, an empty `JAIC_CACHE_DIR` and (on macOS, if `sudo -n /usr/sbin/purge` is allowed) a purged file cache. The ratio is candidate over baseline per round, with a bootstrap 95% interval, and the verdict is only given when the interval excludes 1. Build modes also record the executable's size, instruction count and hardware counters. Results go to `playground/bench/<timestamp>/` (`summary.md`, `results.json`, `raw.csv`, `inputs.json`, `command.txt`).
  - **Same linker:** `--linker PATH` links every binary with one file, so only the compiling binary differs. A jaic binary gets it as `JAIC_LINKER`. Any other binary cannot be told, so `--reference-linker PATH` names the file its bundled linker is (make that a link to the shared linker); `compare` exits unless both are the same file. `summary.md` and `results.json` record the linker.
- **Quiet machine** (`quiet.py`): refuses to start when the load is above `--max-load` or the CPU is throttled, unless `--force`.
- **Sandbox**: binaries and the programs they build run through `tools/bench/sandbox.py` (no network, limited reads, writes only to scratch). A compiler may read its own install: the folder its binary is in, or that folder's parent when it is a `bin/`. A built program gets only the system folders, Homebrew and the run's own folders, not the compiler's install. Compile-time code (`#run`) runs inside the compiler, so it can read the install. `--no-sandbox` turns it off; `--sandbox-read PATH` adds a readable folder.
- **Locked install**: a compiler from a folder locked with [`tools/lockdown`](lockdown.md) is passed as its launcher. `sandbox.py` does not wrap a launcher (a sandboxed process cannot start a set-user-ID program); it passes the sandbox's paths as `--read=`/`--write=` arguments, and the launcher applies the same sandbox. The run's scratch is under `/private/tmp`, writable by every user, because the compiler writes as the locked folder's account. Execute-only launchers have no `sha256` in the binary facts.
- **Stages across binaries**: every binary builds through one metaprogram, `tools/bench/phase_timing.jai`, which times compiler messages, so different compilers give comparable buckets. It cannot split parsing from type checking.

### Windows

`compile`, `compare`, `lsp`, `stress`, `lint` and `fmt` run on Windows 10 or 11 (x64 or arm64). You need Python 3.11+, the MSVC Build Tools, jaic, and any other compiler you compare. Plug in, use the best-performance power mode, and exclude the benchmark folders from Defender, which is the largest noise source and cannot be detected.

```powershell
$env:PYTHONPATH = "tools"
python tools\bench\main.py compile --compiler "ref=C:\jai\bin\jai.exe" --compiler "jaic=C:\jacket\jaic.exe" --only hello/build --repeat 1
python tools\bench\main.py compare --baseline C:\jai\bin\jai.exe --candidate C:\jacket\jaic.exe --cold-rounds 0
```

- Runs use an AppContainer sandbox (no network, reads limited to system folders and granted paths) and a Job Object for process accounting. A binary linked without relocations cannot start in it; use `--no-sandbox`.
- Windows cannot purge its file cache, so use `--cold-rounds 0`.
- For a stronger wall, `main.py wsb` writes a Windows Sandbox configuration that runs the harness in an offline VM.
- Windows numbers are not comparable with macOS or Linux numbers. Code: `winapi.py`, `winjob.py`, `winsandbox.py`, `cmd_wsb.py`.

## Extending the harness

- **New compile workload:** add it to `all_workloads()` in `workloads.py` (source, category, a `Plan` per mode). Set `compare_output` when output is deterministic and `runtime` to time the executable.
- **Corpus projects with native libraries** (`native_libs=True`, such as `focus`): both harnesses set `JAIC_NATIVE_LIBS` to the built libraries, put them first on `PATH` on Windows, and copy the host's `platform_files` from `tools/corpus/upstream-smoke.json` into the project, as the upstream smoke does. A missing library skips the workload with the `build_native_libs.py` command that builds it.
- **`compare` steps:** a build or optimized job runs both binaries through the phase-timing metaprogram, so any compiler, the reference included, gets front end, codegen and link columns. A check job takes them from `-timings`, so only when both binaries are jaic.
- **New jaic phase:** wrap the code in `timings::time("name", ...)` in `crates/jaic-cli/src/main.rs`, add it to `JaicTimings` in `stages.py`, and update `timings_report_phases` in `crates/jaic-cli/tests/cli.rs`.
- **New LSP probe:** add a function and a `Probe` in `lsp_session.py`.
- **New stress action:** add a method to `Run` in `cmd_stress.py` and a weight in `Run.run`. Keep the model of each open document (`Doc`) in step with every edit it sends, or later positions drift.
- **New lint or fmt scenario:** add a `Scenario` in `cmd_lint.py` or `cmd_fmt.py`.
- **A compiler with another command line:** subclass `Dialect` in `dialects.py`.
- **`compare` internals:** workloads in `cmd_compare.py`, noise thresholds in `quiet.py`, statistics in `pairing.py`.
- **Process ownership:** `measure.py` handles POSIX cleanup and file destinations; `winjob.py` owns Windows job lifetime. Preserve exception cleanup and caller-owned streams when extending either path; regressions are in `test_compile_cmd.py` and `test_windows.py`.
- `jaic -timings` goes before a lone `-`. Seatbelt matches real paths (`/private/var/folders`).
- **Reference executables vary between builds:** the same optimized program from the reference compiler comes out in two sizes (about 191 KB and 208 KB for `jai-crypto-run`, about 1 in 3 builds, with 7 KB more code: a few procedures such as `print_u64_base_n` are laid out differently), whatever the output path or scratch folder. Its retired instructions stay within 0.1% in both cases and jaic's output is byte-identical every build, so compare retired instructions; read `file bytes`, `instructions in code` and `cycles` of a reference build only as one of two outcomes.

## Profiling

- **Interpreter:** `-profile` counts calls, blocks and instructions per procedure and prints the top 40 to stderr. Counts are comparable across interpreter changes because they count IR.
- **Native:** `cargo build --profile profiling -p jaic-cli`, then `samply record --save-only --unstable-presymbolicate -o prof.json.gz -- target/profiling/jaic first.jai -check`, then `just profile-report prof.json.gz --top 30` (`--callers NAME`, `--within NAME`, `--without NAME`).
- **Comparing two builds:** keep the old binary, alternate both on the same workload at least five times, and compare medians and minimums (`bench compile --compiler before=... --compiler after=...`).

## Options and environment

`CARGO_TARGET_DIR` locates the default binaries; `--compiler`, `--server`, `--jailint`, `--jaifmt` override. `JACKET_OUTPUT_DIR` moves `target/bench/`. `compare` also takes `--max-load`, `--force`, `--no-purge`, `--program-runs`, `--baseline-env`/`--candidate-env`, `--linker`, `--reference-linker`, `--out-dir`. The `compile-bench.yml` workflow is a manual dispatch on `macos-15` and never fails a PR.

## Requirements

Python 3.11+ (standard library only), release builds of the tools being measured, the corpus (`tools/fetch_upstreams.py`) and native libraries for the real-project workloads, node for the wasm formatter, samply for native profiles.
