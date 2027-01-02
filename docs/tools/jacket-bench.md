# `jacket bench`

`jacket bench` runs the procedures with a `@bench` note. Each is built optimized and measured in a process of its own, and the report follows criterion's: time per iteration with a bootstrap confidence interval, the change from a saved baseline with a p-value and a verdict, and the outliers. Which procedures are found (in `benches/`, `tests/` or any other `.jai` file of the project, a library's own files included, as for [tests beside the code](jacket-test.md#tests-beside-the-code)), and how `-E` filters, `@only` and `--format` behave, are as in [`jacket test`](jacket-test.md).

The [benchmarking chapter](../book/benchmarking.md) teaches writing benchmarks and reading the results. The runner needs a `jaic` with the LLVM backend.

The exit status is 0, or 1 when a benchmark failed or regressed by more than `--max-regression`, or 2 for a usage error, a missing baseline or a build that doesn't compile.

## Comparing a change

To see what a change did, save a baseline before making it and compare afterwards, with other programs closed so the numbers hold still:

```sh
jacket bench --save-baseline before
# make the change
jacket bench --baseline before parse      # only benchmarks whose name contains "parse"
```

Baselines are kept in `target/keep/bench-baselines/`, which `jacket clean` leaves alone. A run in which every benchmark failed leaves the saved baseline as it was. The flags that control measuring (`--samples`, `--warmup`, `--measure-ms`, `--resamples`, `--noise-threshold`, `--significance`) and their defaults are in the [command-line reference](../reference/tools.md#benchmarking). The selection and build options are those of `jacket test`.
