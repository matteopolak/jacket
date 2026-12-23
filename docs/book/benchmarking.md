# Benchmarking

How long does the calculator take to evaluate a line? Timing the whole program with a stopwatch answers a different question, since process startup swamps a few hundred nanoseconds of arithmetic, and the optimizer is free to delete work whose result nobody reads. `jacket bench` deals with both.

## Writing a benchmark

A benchmark is a procedure with a `@bench` note that takes a `*Bench` and puts the code to be measured in a `for b` loop. They live in a `benches` folder, next to `tests`:

```jai fragment program=../examples/calc-library/calc/benches/calculate.jai
one_line :: (b: *Bench) {
    line := "max(width, height) * 2 - width ^ 2";
    set_bytes(b, line.count);

    for b {
        value := calculate(black_box(line), VARIABLES, .[],, allocator = temp);
        black_box(value);
        reset_temporary_storage();
    }
} @bench
```

The loop decides for itself how many times to go around. Everything before it is setup and isn't timed. `black_box` returns its argument while hiding it from the optimizer, so that wrapping the input stops the compiler from working out the answer in advance, and wrapping the result stops it from discarding the work. Temporary storage is reset on each pass for the same reason as in [the calculator](memory.md): without that it grows for as long as the benchmark runs.

`set_bytes` says how much input one pass handles, and the report then includes throughput. Its counterpart `set_items` does the same for a count of things, as in this second benchmark, which evaluates a sum of a thousand terms:

```jai fragment program=../examples/calc-library/calc/benches/calculate.jai
    set_items(b, 1000);

    for b {
        value := calculate(black_box(line), VARIABLES, .[],, allocator = temp);
        black_box(value);
        reset_temporary_storage();
    }
} @bench @samples(30)
```

## Reading the output

Unlike tests, benchmarks are built with optimizations by default:

```console cwd=../examples/calc-library/calc cache
$ jacket bench
❯ calc  bench
  one_line         271.9 ns ± 0.865       125.1 MB/s
  long_sum         48.22 µs ± 0.098       20.74 M/s
✓ 2 benchmarks in 3.61 s

one_line: R² 1.000 after 2 attempts
```

Each row has the time for one pass with an estimate of its uncertainty, then the throughput. The notes underneath are about how far to trust them. R² says how well the samples fit a straight line, where 1 is perfect, and outliers are samples far from the rest, usually a sign that something else was using the machine. `@samples(30)` takes fewer samples for a slower benchmark, and `@min_time` sets how long one is measured, in milliseconds.

## Comparing with a baseline

A single number says little. What you usually want to know is what a change did, so save the current results under a name before making it:

```console cwd=../examples/calc-library/calc cache
$ jacket bench --save-baseline main
❯ calc  bench
  one_line         289.2 ns ± 3.774       117.6 MB/s
  long_sum         52.02 µs ± 0.628       19.22 M/s
  saved      baseline target/keep/bench-baselines/main.json
✓ 2 benchmarks in 3.70 s

one_line: 6 of 50 measurements are outliers (2 low mild, 1 high mild, 3 high severe)
long_sum: R² 0.996 after 2 attempts; 2 of 30 measurements are outliers (1 high mild, 1 high severe)
```

Suppose somebody then decides that `Width` and `width` should be the same variable, and makes the lookup lowercase both names before comparing them:

```jai fragment program=../examples/benchmarking/slower/calc/parse.jai
find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if to_lower_copy(it.name,, temp) == to_lower_copy(name,, temp) return it.value, true;
    return .{}, false;
}
```

Running against the saved baseline shows what that convenience costs:

```console cwd=../examples/benchmarking/slower/calc seed=../examples/benchmarking/calc-baseline.json:target/keep/bench-baselines/main.json cache
$ jacket bench --baseline main one_line
❯ calc  bench · baseline main
  one_line         484.4 ns ± 3.619       70.20 MB/s      ▲ 76.5%
✓ 1 benchmark in 2.35 s

one_line: R² 0.998 after 2 attempts
```

The last column is the change in time per pass, and a change too small to tell from noise doesn't count as a regression or an improvement. In CI, `--max-regression 10` makes the run fail when anything got more than ten percent slower.

Timings depend on the machine, so compare runs made on the same one, with as little else running as you can manage.

Selecting benchmarks works as it does for [tests](testing.md#running-tests), so `jacket bench one_line` runs one of them. [jacket bench](../tools/jacket-bench.md) covers the measuring flags, where baselines are kept and the other output formats.
