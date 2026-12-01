# Performance gate

`tools/bench/gate.py` fails a change that makes the compiler allocate or execute noticeably more for a fixed set of compiles. `.github/workflows/perf-gate.yml` runs it on pull requests and pushes to main that touch the compiler, the stdlib or the gate. [`compile-bench.yml`](benchmarks.md) measures wall-clock time but can't block, since shared runners are noisy.

## Gated compiles

Fixed single-threaded compiles (`-serial_parse -threads 1`):

- hello world, `-check` and native;
- corpus-shaped `tools/benchgen.py` programs ([`tools/corpus-shape.json`](../../tools/corpus-shape.json)): 2,000 lines (`-check` and native), 10,000 lines (`-check` and native), and 60,000 lines in one file and in eight (`-check`);
- `gen-2k/meta`, a metaprogram that reads every `Message_Typechecked` (guards the export of code trees to metaprograms);
- the examples `game2d/game`, `editor`, `sitegen` and `kvdb` with `-check`, for what generated code lacks: modules, polymorphs and compile-time code. A change to these examples moves their numbers, so it updates the baseline too;
- about 60 reviewed [upstream projects](upstream-corpus.md) with `-check`, one entry file each, from Jails and generated-code libraries down to small examples.

All workloads run; a failure lists every workload that failed, with the end of its output.

## Upstream projects

`tools/bench/gate-corpus.json` lists them, one entry per project:

```json
{"path": "rluba--jaison/tests.jai"},
{"path": "SogoCZE--Jails/server/main.jai", "args": ["-import_dir", "../modules"]}
```

An entry whose check fails on purpose, because jaic applies a stricter rule than other compilers, carries `"expected_failure": {"reason": "...", "output_contains": "..."}`. While the compile fails with output containing `output_contains`, the gate reports it and skips it: no measurement, no baseline entry. A different failure still fails the gate. A compile that succeeds fails the gate until the entry is removed.

`gate.py --fetch` fetches them (`tools/fetch_upstreams.py --only`, with the projects they link). Each is copied into the scratch folder and compiled in the `tools/bench` sandbox: no network, writes only to the scratch folder. A missing project or sandbox fails with the command that fixes it.

To add one:

1. Pick an entry from `tools/upstream-cases.json` that is not `disabled`, not `"review": "pending"` and needs no `setup`, `copy` or `link`.
2. Run `tools/corpus/scan_upstream.py <owner>--<repo>` and read every build-context finding, plus the `#run` code and build program the entry reaches.
3. Leave out entries whose compile-time code runs host tools to do its work (a C compiler, an assembler, cmake): their counts would follow the machine. A version stamp from `git rev-parse` fails the same way everywhere and is fine.
4. Check that it passes `-check` on Linux, then update the baseline.

Per compile:

| Metric | Source | Threshold |
| --- | --- | --- |
| `alloc_blocks` | `jaic-alloc: total` line of `jaic -timings` | +2% |
| `alloc_bytes` | same line | +3% |
| `instructions` | `valgrind --tool=cachegrind` "I refs" of the `jaic` process | +4% |

Allocation counts are exact from run to run; instructions vary a hair. A metric more than 5% below baseline prints a note to update it, so improvements are locked in. The baseline, `tools/bench/gate-baseline.json`, has one entry per platform (`linux-x86_64`). A platform without an entry measures but passes; without valgrind only allocations are compared.

## Updating the baseline

When growth is intended, regenerate it on the CI runner type:

1. Run the "performance gate" workflow on your branch with `update` ticked.
2. Download the `gate-baseline` artifact and replace `tools/bench/gate-baseline.json`.
3. Commit it with the change that moved the numbers, and say why.

Locally, `PYTHONPATH=tools python3 tools/bench/gate.py --update --baseline /tmp/mine.json` records your own platform without touching the committed file.

## Cranelift and the allocation counts

Unoptimized builds are written by Cranelift, a Rust library, unless it cannot build the program; LLVM is C++. The allocation counts see only Rust code, so moving code generation to Cranelift adds its allocations to `codegen` (about 35 MB and 90,000 blocks for `gen-2k`, which LLVM spends in C++ and the counters never saw). The baseline's `alloc_bytes` and `alloc_blocks` for `build` workloads rose for that reason, not because the compiler does more work. `instructions` is the cost measure for builds: on the x86-64 runner, Cranelift executes about 47% fewer than LLVM for `gen-2k/build` and 43% fewer for `hello/build`.

A program that uses an intrinsic Cranelift cannot compile is found before any function is compiled and goes to LLVM whole, so it costs what an LLVM build costs. The `cpuid` and `xgetbv` helpers in the standard library once sent `gen-2k/build` that way; Cranelift now compiles both. When a workload's build instructions rise again, look for a `Backend llvm ... (fallback: Cranelift does not support ...)` line first.

## Changing the gate

- Workloads: `workloads()` in `gate.py`. Changing one makes the baseline stale; update it in the same commit.
- Thresholds: `THRESHOLDS`; `--threshold 2` doubles them for one run.
- Another platform: add a job on its runner and its baseline entry.

The workflow builds the lazy pair releases ship (`jaic-cli` with `lazy-llvm` and `libjaic_backend`, [lazy backend](../compiler/lazy-backend.md)), so the numbers include opening the library; its LLVM links dynamically, the archives' statically. Switching from a default `jaic-cli` build makes the baseline stale: run the update workflow once.

Needs a release `jaic`, valgrind (Linux only), `tools/benchgen.py`, the upstream projects (`gate.py --fetch`) and a sandbox (`bwrap` on Linux).
