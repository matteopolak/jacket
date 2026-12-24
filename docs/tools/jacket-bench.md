# `jacket bench`

`jacket bench` runs the procedures with a `@bench` note. Each is built optimized and measured in a process of its own, and the report follows criterion's: time per iteration with a bootstrap confidence interval, the change from a saved baseline with a p-value and a verdict, and the outliers. Which procedures are found (in `benches/`, `tests/` or any other `.jai` file of the project, a library's own files included, as for [tests beside the code](jacket-test.md#tests-beside-the-code)), and how `-E` filters, `@only` and `--format` behave, are as in [`jacket test`](jacket-test.md).

The [benchmarking chapter](../book/benchmarking.md) is about writing benchmarks and reading the results. This page is about the runner.

The exit status is 0, or 1 when a benchmark failed or regressed by more than `--max-regression`, or 2 for a usage error, a missing baseline or a build that doesn't compile.

## Comparing a change

To see what a change did, save a baseline before making it and compare afterwards, with other programs closed so the numbers hold still:

```sh
jacket bench --path benchmarks/bench --save-baseline before
# edit stdlib/...
jacket bench --path benchmarks/bench --baseline before table_
```

Baselines are kept in `target/keep/bench-baselines/` and aren't committed. A run in which every benchmark failed leaves the saved baseline as it was. The flags that control measuring (`--samples`, `--warmup`, `--measure-ms`, `--resamples`, `--noise-threshold`, `--significance`) and their defaults are in the [command-line reference](../reference/tools.md#benchmarking). The selection and build options are those of `jacket test`.

## The repository's benchmarks

The standard library's suite is in `benchmarks/bench/benches/`, one file per area, such as `tables.jai`, `sorting.jai` and `string_ops.jai`. Words after the path run the benchmarks whose names contain one of them (`jacket bench --path benchmarks/bench table_ utf8_`), and `-E 'file(tables)'` runs one file. Byte search and log scanning are under `jacket bench --path benchmarks/stdlib`, and each extension keeps its own in `benches/`, run with `jacket bench --path stdlib/Extensions/<Module>`, one `@bench` for each input and mode. A cheap per-element benchmark runs one step of its loop per iteration and reports nanoseconds. The others do a fixed amount of work per iteration, such as sorting a few million integers, and report milliseconds, sampled in flat mode.

Some read data that isn't in the repository. `python3 tools/portable/build_portable.py bench` prepares it, or name the suites you want (`bench csv`, `bench archive`, `bench json`); only `json` downloads anything. The glTF benchmark needs a sample model of 1.1 GB from `python3 tools/conformance/gltf/fetch.py --samples`. A benchmark whose input is missing fails with the command to run. Generated data and scratch files go under `target/`, or wherever `JACKET_OUTPUT_DIR` points.

The runner needs `Extensions/Testing` and its Discovery plugin, and a `jaic` with the LLVM backend. For measuring the compiler and tools themselves there's a separate harness, [`tools/bench`](../maintainers/tools/benchmarks.md).
