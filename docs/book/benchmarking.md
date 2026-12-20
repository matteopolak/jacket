# Benchmarking

Tests say whether `slugify` is right. They don't say whether it is fast, or whether a change made it slower. A benchmark is a procedure with a `@bench` note. `jacket bench` builds it optimized, times it in its own process and reports the time per iteration with a confidence interval. It can also compare a run with an earlier one and tell you whether the difference is real.

## A first benchmark

This benchmarks `slugify` from the library in [Testing](testing.md). Put benchmarks in a `benches/` folder next to `module.jai`:

```jai fragment
// slugs/benches/slugify.jai
#import "Basic";
#import "Extensions/Testing";
#import "slugs";

short_title :: (b: *Bench) {
    title := "Hello, World!";

    for b {
        slug := slugify(black_box(title));
        black_box(slug.count);
        free(slug);
    }
} @bench

long_title :: (b: *Bench) {
    title := "The Quick Brown Fox Jumps Over The Lazy Dog, Again And Again";
    set_bytes(b, title.count);

    for b {
        slug := slugify(black_box(title));
        black_box(slug.count);
        free(slug);
    }
} @bench @samples(30)
```

```console cwd=../examples/benchmarking/slugs cache
$ jacket bench short_title long_title
> slugs  bench
  short_title      553.9 ns +/- 56.33     -      1 allocs
  long_title       1.101 µs +/- 0.173     54.49 MB/s     1 allocs
+ 2 benchmarks in 17.61 s

short_title: R² 0.612 after 3 attempts; 5 of 50 measurements are outliers (1 high mild, 4 high severe)
long_title: R² 0.587 after 3 attempts; 1 of 30 measurements are outliers (1 high mild)
```

A benchmark takes a `*Bench`, or nothing, and wraps the work it measures in `for b { ... }`. The runner picks how many times the body runs and `jacket bench` divides by it. `break` and `continue` work as in any `for`.

## Writing a benchmark

Wrap what goes in and what comes out in `black_box`. The optimizer sees through a constant input and deletes work whose result nobody reads, and then the benchmark times an empty loop. A time of about 0.3 ns is the sign.

```jai fragment
result := compute(black_box(input));
black_box(result);
```

Work that must happen once, before the loop, such as building the input, runs once per sample. The clock starts at the first iteration of `for b`, so that work is not timed:

```jai fragment
many_titles :: (b: *Bench) {
    titles: [..] string;
    for 0..99 array_add(*titles, tprint("Title Number %", it));
    set_items(b, titles.count);

    for b {
        for titles {
            slug := slugify(it);
            black_box(slug.count);
            free(slug);
        }
    }
} @bench @min_time(500)
```

```console cwd=../examples/benchmarking/slugs cache
$ jacket bench many_titles
> slugs  bench
  many_titles      54.78 µs +/- 23.16     1.825 M/s      100 allocs
+ 1 benchmark in 5.85 s

many_titles: R² 0.154 after 3 attempts; 10 of 50 measurements are outliers (2 high mild, 8 high severe)
```

| Call or note | Effect |
| --- | --- |
| `black_box(value)` | returns `value`, opaque to the optimizer |
| `set_bytes(b, n)` | `n` bytes are processed per iteration: adds a `thrpt` line in MB/s |
| `set_items(b, n)` | `n` items per iteration: `thrpt` in items per second |
| `pause_timer(b)`, `resume_timer(b)` | stop and restart the clock and the allocation count inside the loop, for per-iteration setup or teardown |
| `start_timer(b)`, `stop_timer(b)`, `iteration_count(b)` | for work that other threads do: the bench starts the clock, waits, stops it, and hands `iteration_count(b)` iterations to the workers instead of using `for b` |
| `@samples(N)` | measurements to take, instead of 50 |
| `@min_time(MS)` | time to spend measuring, instead of 1000 ms |
| `@only(...)`, `@skip_on(...)`, `@needs(...)`, `@timeout(SECONDS)` | as for [tests](testing.md#options) |

Benchmarks can also sit in `tests/*.jai` next to your tests. `jacket bench` runs only the `@bench` procedures, and `jacket test` doesn't run them.

## Reading the output

```console cwd=../examples/benchmarking/slugs cache
$ jacket bench --exact long_title
> slugs  bench
  long_title       1.169 µs +/- 0.218     51.34 MB/s     1 allocs
+ 1 benchmark in 7.04 s

long_title: R² 0.632 after 3 attempts; 1 of 30 measurements are outliers (1 high mild)
```

One row per benchmark, sized to its content:

- `Time ± spread` is the best estimate of the time of one iteration and half the width of its 95% confidence interval. A small spread means a steady result.
- `Throughput` appears when a benchmark called `set_bytes` or `set_items`.
- `Allocs` counts allocations per iteration, in the loop only. It is left out when no benchmark allocates.
- A note under the table says what is unusual: `R²` says how well the samples lie on a straight line, as they should when time grows with the number of iterations. Below 0.99 the runner measures again, up to three times (`3 attempts`); a low value on a machine doing other work is normal, so close other programs and run again. Outliers are measurements far from the rest; a few high ones are usual and are already accounted for. `clock paused per iteration` means the benchmark calls `pause_timer`; each pause costs two reads of the clock, so use it only when an iteration is long next to that (a microsecond or more).

`--format json` has the full intervals, the median and the p-value.

Pick benchmarks by name like tests: `jacket bench long`, `jacket bench --exact long_title`, `jacket bench -E 'file(**/slugify.jai)'`. `--list` prints them without running anything.

## Comparing with a baseline

Save the numbers before you change something:

```console cwd=../examples/benchmarking/slugs cache
$ jacket bench --save-baseline main
> slugs  bench
  short_title      595.7 ns +/- 109.3     -      1 allocs
  long_title       1.024 µs +/- 0.439     58.57 MB/s     1 allocs
  many_titles      55.55 µs +/- 13.27     1.800 M/s      100 allocs
  saved      baseline target/keep/bench-baselines/main.json
+ 3 benchmarks in 19.10 s

short_title: R² 0.388 after 3 attempts; 3 of 50 measurements are outliers (2 high mild, 1 high severe)
long_title: R² 0.214 after 3 attempts; 3 of 30 measurements are outliers (2 high mild, 1 high severe)
many_titles: R² 0.383 after 3 attempts; 4 of 50 measurements are outliers (4 high mild)
```

Change the code, then compare. Here `slugify` was changed to copy every character into a string of its own:

```console cwd=../examples/benchmarking/slower/slugs cache
$ jacket bench --baseline main long_title
> slugs  bench . baseline main
  long_title       9.419 µs +/- 3.777     6.370 MB/s     49 allocs  ^ 3403.9%
+ 1 benchmark in 6.58 s

long_title: R² 0.267 after 3 attempts; 4 of 30 measurements are outliers (3 high mild, 1 high severe)
```

The `Change` column is the estimated change against the baseline: red `slower`, green `faster`. The words come from a test with a p-value:

| Shown | Meaning |
| --- | --- |
| `slower` / `faster` | p is below 0.05 and the whole interval lies beyond the noise threshold (2%) |
| `within noise` | the change is real but smaller than the threshold |
| `no change` | p is above 0.05 |
| `new` | the benchmark is not in the baseline |

The verdict is only as good as the machine is quiet. Here is the same benchmark on unchanged code, run while another program kept several cores busy:

```console cwd=../examples/benchmarking/unchanged/slugs cache
$ jacket bench --baseline main long_title
> slugs  bench . baseline main
  long_title       1.351 µs +/- 0.294     44.41 MB/s     1 allocs  ^ 402.6%
+ 1 benchmark in 6.93 s

long_title: R² 0.514 after 3 attempts; 1 of 30 measurements are outliers (1 high severe)
```

Close other programs before you compare, and compare runs from the same machine. A baseline written by another version of the format is refused; save it again.

To fail a build on a slowdown, add a limit. The exit status is 1 when a benchmark regressed by more than that many percent:

```console cwd=../examples/benchmarking/slower/slugs cache fails
$ jacket bench --baseline main --max-regression 10 long_title
> slugs  bench . baseline main
  long_title       6.147 µs +/- 1.629     9.761 MB/s     49 allocs  ^ 2186.6%
x 1 benchmark in 7.02 s  1 error

long_title: R² 0.488 after 3 attempts
error: long_title is 2186.6% slower than the baseline (limit 10%)
```

`target/` is ignored by git. To keep a baseline for CI, commit a copy of `target/keep/bench-baselines/NAME.json` and copy it back to that folder before the run, or save one in the job before the change under test. Numbers from different machines don't compare; keep the baseline and the run on the same one.

## JSON

`--format json` writes one JSON object to standard output (progress goes to standard error), for scripts:

```sh
jacket bench --format json long > result.json
```

The top level holds `schema`, `os`, `cpu`, `confidence_level`, `noise_threshold_percent` and `results`. Each result has:

| Field | Value |
| --- | --- |
| `name`, `file`, `line` | the benchmark; `file` is relative to the project folder |
| `time_ns`, `mean_ns`, `median_ns` | `{low, estimate, high}`, in nanoseconds per iteration |
| `r_squared`, `outliers` | fit quality; counts as `high_mild`, `high_severe`, `low_mild`, `low_severe` |
| `mb_per_s`, `items_per_s` | throughput, when set |
| `allocs_per_iteration`, `alloc_bytes_per_iteration` | allocations per iteration |
| `instructions_per_iteration`, `instructions_error` | instructions per iteration, for a benchmark that called `count_instructions(b)`; `null` and the reason when the machine cannot count them |
| `paused` | the benchmark pauses its clock inside the loop |
| `sample_iterations`, `sample_ns` | the raw samples |
| `baseline` | with `--baseline`: `change` (a fraction), `change_percent`, `p_value`, `verdict` |

A saved baseline is this same file.

## Options

| Flag | Default | |
| --- | --- | --- |
| `--samples N` | 50 | measurements per benchmark |
| `--measure-ms MS` | 1000 | time spent measuring each |
| `--warmup MS` | 100 | least warm-up before measuring |
| `--noise-threshold PCT` | 2 | changes smaller than this are noise |
| `--significance P` | 0.05 | p-value cutoff |
| `--resamples N` | 100000 | bootstrap resamples for the intervals |

Selection and build flags are those of [jacket test](testing.md#running-tests). A flag after `--` that picks an optimization level replaces the default one. The exit status is 0, 1 when a benchmark failed or regressed past `--max-regression`, and 2 for a usage error, a missing baseline or a build that doesn't compile. Every flag is in the [command-line reference](../reference/tools.md#benchmarking).
