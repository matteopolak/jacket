# Fuzz

`Extensions/Fuzz` builds random arguments for your procedures and runs them in bulk to find crashes. It is experimental.

```jai
#import "Extensions/Fuzz";
```

## Making values

`gen(*rng, T)` makes a value of any type from its layout. It favors the cases that tend to break code: zero, the smallest and largest integers, NaN, empty strings, and malformed UTF-8. A seeded `Rng` makes the same values every time.

```jai
r: Rng;
rng_seed(*r, 7);
first := copy_string(gen(*r, string));
case_end(*r);        // frees what the case allocated

rng_seed(*r, 7);
again := gen(*r, string);
assert(first == again);
case_end(*r);
```

## Running cases

A `Case` names a procedure and the call to make with an `Rng`. `run_cases` runs a table of them from the command line:

- `--seed N` and `--count N` choose the first seed and how many seeds to try for each case.
- `--only NAME` runs one case, and `--list` lists them.
- `--max-len N` bounds the length of generated strings and arrays.

Before each call the runner prints `CASE <name> <seed> <max_len>`, so when the process dies the last line names the culprit and the seed that reproduces it.

`run_engine` hands the same cases to libFuzzer. Build the program with `-sanitize address,fuzzer` ([sanitizers](../targets/sanitizers.md)); the program starts the engine itself.

## The standard library's own fuzzing

The standard library is fuzzed with a driver that writes the case table for every exported procedure of a module. See [stdlib fuzzing](../maintainers/tools/stdlib-fuzzing.md).
