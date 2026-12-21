# `jacket bench`

`jacket bench` runs the procedures that have a `@bench` note. It builds them optimized, measures each in its own process, and reports in the manner of criterion: time per iteration with a bootstrap confidence interval, the change against a saved baseline with a p-value and a verdict, and outliers. Discovery (a `@bench` procedure in `benches/`, `tests/`, or any other `.jai` file of the project, including a library's own files; see [tests beside the code](jacket-test.md#tests-beside-the-code)), `-E` filters, notes such as `@only`, and `--format` are those of [`jacket test`](jacket-test.md).

How to write and read benchmarks is in the [benchmarking chapter](../book/benchmarking.md); this page covers how the runner works.

Exit status: 0; 1 when a benchmark failed or regressed past `--max-regression`; 2 for a usage error, a missing baseline or a build that does not compile.

## Measuring flags

The measuring flags (`--samples`, `--warmup`, `--measure-ms`, `--resamples`, `--noise-threshold`, `--significance`) and their defaults are in the [command-line reference](../reference/tools.md#benchmarking); the selection and build options are those of `jacket test`. Close other programs for steadier numbers.

## Comparing a change

To see what a change did, save a baseline first and compare against it:

```sh
jacket bench --path benchmarks/bench --save-baseline before
# edit stdlib/...
jacket bench --path benchmarks/bench --baseline before table_
```

Baselines go to `target/keep/bench-baselines/` and are never committed. Close other programs first.

## Where the benchmarks are

- The standard library's suite is `benchmarks/bench/benches/`, one file per area (`tables.jai`, `sorting.jai`, `string_ops.jai`, `formatting.jai`, `arrays.jai`, `allocators.jai` and more). `jacket bench --path benchmarks/bench table_ utf8_` runs the benchmarks whose names contain one of the words; `-E 'file(tables)'` runs one file.
- Byte search and log scanning run with `jacket bench --path benchmarks/stdlib`.
- Extension benchmarks live in each module's `benches/` folder and run with `jacket bench --path stdlib/Extensions/<Module>`. Each input and mode is a distinct `@bench`.
- Cheap per-element benchmarks run one loop step per iteration and report nanoseconds. The others do a fixed amount of work per iteration (sorting a few million integers) and report milliseconds, sampled in flat mode.

## External data

Some benchmarks read data that is not in the repository. Prepare it with `python3 tools/portable/build_portable.py bench`. Name suites to prepare only those (`bench csv`, `bench archive`, `bench json`); `json` downloads and the others work offline. The glTF benchmark reads a sample model that `python3 tools/conformance/gltf/fetch.py --samples` downloads (1.1 GB). A missing input fails with the command to run. Generated data and scratch files go under `target/`, relocated by `JACKET_OUTPUT_DIR`.

## Requirements

`Extensions/Testing` and its Discovery plugin; `jaic` with the LLVM backend. [`tools/bench`](../maintainers/tools/benchmarks.md) is the maintainer harness for the compiler and tools; the standard library's suite is in stdlib benchmarks.
