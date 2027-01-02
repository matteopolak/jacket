# Benchmarks and profiling

There are two kinds of measurement. The performance gate counts allocations and instructions, which repeat exactly, and fails a pull request that raises them. The harness in `tools/bench` times the compiler, the language server, the linter and the formatter on your machine, for when you want to know whether a change helped. To benchmark Jai code, use [`jacket bench`](../../tools/jacket-bench.md).

## The CI gate

`tools/bench/gate.py` compiles a fixed set of programs on one thread and compares the counts with `tools/bench/gate-baseline.json`, and `tools/bench/scaling.py` fails a change that makes a compile or an editor session grow faster than its input. Both run in `perf-gate.yml` on changes to the compiler, the standard library or the examples. If a change is meant to cost more, regenerate the baseline with `--update` on Linux and commit it. The gate's docstring lists what it compiles.

## Timing a change

```sh
python3 tools/bench/main.py compile --compiler jaic=target/release/jaic
python3 tools/bench/main.py compare --baseline OLD/jaic --candidate NEW/jaic
python3 tools/bench/main.py lsp
python3 tools/bench/main.py stress --workspace repo --seed 1
python3 tools/bench/main.py startup
python3 tools/bench/main.py lint
python3 tools/bench/main.py fmt
```

`compile` times one or more compilers on the same workloads, from hello world and generated programs to real projects of the [corpus](upstream-corpus.md), and `--backends llvm,direct` compares code generators. `compare` is the careful A/B of two `jaic` builds. `lsp` times single requests, `startup` the first minute of an editor on a large project, and `stress` watches the server's memory over a long editing session.

Each writes JSON and a Markdown summary under `target/bench/`. To find regressions, keep an earlier result and compare against it, which exits 1 when wall time, CPU time or memory grew beyond the noise:

```sh
python3 tools/bench/main.py compile --out before.json
python3 tools/bench/main.py compile --compare before.json
```

Only compare runs from one machine, and don't commit results. The harness refuses to start on a busy or throttled machine unless you pass `--force`. It needs Python 3.11 or newer, release builds of the tools it measures, and for the real projects the corpus and `just build`; `--count-instructions` adds retired instructions, which vary much less than time.

Compilers and the programs they build run in a sandbox with no network and limited file access, because a workload's compile-time code runs inside the compiler. On Windows also plug in, use the best performance power mode, exclude the benchmark folders from Defender and pass `--cold-rounds 0` to `compare`, since Windows can't drop its file cache.

## Profiling

- Interpreted code: `jaic -profile` counts calls, blocks and instructions for each procedure and prints the most expensive ones.
- Native code: `cargo build --profile profiling -p jaic-cli`, record with `samply record --save-only --unstable-presymbolicate -o prof.json.gz -- target/profiling/jaic first.jai -check`, then `just profile-report prof.json.gz --top 30` (`--callers`, `--within` and `--without` narrow it).
- Code generators: `python3 tools/bench/backend_cost.py --jaic target/release/jaic` counts instructions under callgrind for each backend, and `comptime_cost.py` does the same for compile-time code, split by what it was spent on. Both take `--json` so you can compare two builds.
