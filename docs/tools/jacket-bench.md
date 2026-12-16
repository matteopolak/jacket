# `jacket bench`

`jacket bench` runs the procedures that have a `@bench` note. It builds them optimized, measures each in its own process, and reports in the manner of criterion: time per iteration with a bootstrap confidence interval, the change against a saved baseline with a p-value and a verdict, and outliers. Discovery, `-E` filters, notes such as `@only`, and `--format` are those of [`jacket test`](jacket-test.md).

How to write and read benchmarks is in the [benchmarking chapter](../book/benchmarking.md); this page covers how the runner works.

Exit status: 0; 1 when a benchmark failed or regressed past `--max-regression`; 2 for a usage error, a missing baseline or a build that does not compile.

## How a benchmark runs

- **Where.** A `@bench` procedure (taking nothing or a `*Bench`) sits at file level in a root's `benches/*.jai`, or in a `tests/*.jai` file that contains `@bench`. `jacket test` ignores `benches/`.
- **Build.** The Discovery build as for tests, with the built-in `bench` [build profile](build-profiles.md) (`-O2 -no_runtime_checks -no_debug_info`: LLVM O2, no checks, no debug info). `--profile NAME` or `--release` picks another, `[profile.bench]` changes it, and a flag after `--` that picks a level or flavor replaces those settings. `--interp` and `-os wasm` are refused.
- **Run.** One benchmark at a time, each as `PROGRAM --bench NAME` (`stdlib/Extensions/Testing/bench.jai`, `run_bench`):
  1. Pin to the current core (Linux only).
  2. Warm up until the last five batches agree within 2%.
  3. Take `--samples` linear samples (sample k runs `k * step` iterations) totalling about `--measure-ms`. Very slow benchmarks get flat samples of whole iterations.
  4. Retake the samples (up to three times) if they do not lie on a line (R² under 0.99).
  5. Count allocations in one extra batch.
  6. Print a `bench` record (JSON) with the raw samples.
- **Colour.** The report is coloured as `jacket test`'s is (`report.rs`: `paint`, `color_enabled`): bold names, a highlighted estimate, `change:` and the verdict green, red or dim, dim outliers. `NO_COLOR`, `FORCE_COLOR` and the terminal decide; JSON output is never coloured.
- **Statistics** (`crates/jacket/src/test/bench_stats.rs`, seeded, so one record gives one report): time is the least-squares slope through the origin; intervals are 95% bootstrap intervals; outliers use Tukey's fences. A baseline comparison is *regressed* or *improved* when p is below `--significance` and the whole interval lies beyond `--noise-threshold`, *within noise* when only p passes, and *no change* otherwise.
- The clock and the allocation count start at the first iteration of `for b` and stop when the loop ends, so setup before the loop runs once per sample and is not timed. `pause_timer(b)` and `resume_timer(b)` leave per-iteration setup and teardown out; the report says `clock paused per iteration`, and the record carries `"paused": true`.

- `count_instructions(b)`, called before the loop, adds the instructions the loop retires to the report (`instr`, per iteration). They are counted by the CPU (`perf_event_open`, user space only; Linux on x86-64 and ARM64) in one more batch, without the counting allocator, so they do not depend on the machine's load. Where the machine has no counter or the kernel forbids it, the record has `instructions_error` and the report says why under the table.

The helpers (`black_box`, `set_bytes`, `set_items`, `pause_timer`, `resume_timer`) and the notes (`@samples`, `@min_time`, `@only`, `@skip_on`, `@needs`, `@timeout`) are in the [book chapter](../book/benchmarking.md#writing-a-benchmark).

### Baselines and JSON

`--save-baseline NAME` writes `NAME.json` into `keep/bench-baselines/` of the [output folder](output-folder.md) (`target/` by default), which eviction and a plain `jacket clean` leave alone; `--baseline NAME` compares by benchmark name, and a baseline with another `schema` is refused. `--format json` writes the same object to standard output, with progress on standard error. `schema` changes when a field is removed or changes meaning; the fields are listed in the [book chapter](../book/benchmarking.md#json). Times are ns per iteration; `change` is a fraction.

## Changing the runner

- Benchmark process: `stdlib/Extensions/Testing/bench.jai`. The bench table is written by `registry_source` in `Discovery/module.jai`; notes are checked in `bench_note_problem`.
- Statistics: `bench_stats.rs`. Report, baselines and exit status: `bench.rs`. Flags: `BenchArgs` in `cli.rs`.
- Gotcha: a benchmark is only as honest as its `black_box` calls. If a number looks too good (about 0.3 ns), the optimizer probably deleted the loop.
- Gotcha: `count_allocations` resets temporary storage.

## Measuring flags

The measuring flags (`--samples`, `--warmup`, `--measure-ms`, `--resamples`, `--noise-threshold`, `--significance`) and their defaults are in the [command-line reference](../reference/tools.md#benchmarking); the selection and build options are those of `jacket test`. Close other programs for steadier numbers.

## Requirements

`Extensions/Testing` and its Discovery plugin; `jaic` with the LLVM backend. [`tools/bench`](benchmarks.md) is the maintainer harness for the compiler and tools; the standard library's suite is in [stdlib benchmarks](stdlib-benchmarks.md).
