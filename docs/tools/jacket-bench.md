# `jacket bench`

`jacket bench` runs the procedures that have a `@bench` note. It builds them optimized, measures each in its own process, and reports in the manner of criterion: time per iteration with a bootstrap confidence interval, the change against a saved baseline with a p-value and a verdict, and outliers. Discovery (a `@bench` procedure in `benches/`, `tests/`, or any other `.jai` file of the project, including a library's own files; see [tests beside the code](jacket-test.md#tests-beside-the-code)), `-E` filters, notes such as `@only`, and `--format` are those of [`jacket test`](jacket-test.md).

How to write and read benchmarks is in the [benchmarking chapter](../book/benchmarking.md); this page covers how the runner works.

Exit status: 0; 1 when a benchmark failed or regressed past `--max-regression`; 2 for a usage error, a missing baseline or a build that does not compile.

## Measuring flags

The measuring flags (`--samples`, `--warmup`, `--measure-ms`, `--resamples`, `--noise-threshold`, `--significance`) and their defaults are in the [command-line reference](../reference/tools.md#benchmarking); the selection and build options are those of `jacket test`. Close other programs for steadier numbers.

## Requirements

`Extensions/Testing` and its Discovery plugin; `jaic` with the LLVM backend. [`tools/bench`](../maintainers/tools/benchmarks.md) is the maintainer harness for the compiler and tools; the standard library's suite is in [stdlib benchmarks](../maintainers/tools/stdlib-benchmarks.md).
