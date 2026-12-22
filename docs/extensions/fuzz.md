# Fuzz

`Extensions/Fuzz` builds random arguments for your procedures and calls them in bulk to find crashes. It's `@experimental`. `gen(*rng, T)` makes a value of any type from its layout, favouring what tends to break code (zero, the smallest and largest integers, NaN, empty strings, malformed UTF-8), and a seeded `Rng` makes the same values every time. A `Case` names a procedure and the call to make with an `Rng`, and `run_cases` runs a table of them:

```jai
#import "Basic";
#import "Extensions/Fuzz";

parse_digits :: (text: string) -> int {
    value := 0;
    for text if it >= #char "0" && it <= #char "9" value = value * 10 + (it - #char "0");
    return value;
}

main :: () {
    r: Rng;
    rng_seed(*r, 7);
    first := copy_string(gen(*r, string));
    case_end(*r);                               // frees what the case allocated
    rng_seed(*r, 7);
    print("%\n", gen(*r, string) == first);
    case_end(*r);

    cases := Case.[
        .{ name = "parse_digits", run = (r: *Rng) { parse_digits(gen(r, string)); } },
    ];
    exit(run_cases(cases));
}
```

With `--count 2`, as in `jaic main.jai -interp -- --count 2`, it prints:

```text
true
CASE parse_digits 1 256
CASE parse_digits 2 256
DONE 2
```

`run_cases` reads `--seed N` and `--count N` for the first seed and the seeds per case, `--only NAME` to run one case, `--list` to list them and `--max-len N` to bound generated strings and arrays. It prints `CASE <name> <seed> <max_len>` before each call, so when the process dies the last line names the culprit and the seed that reproduces it. `Case.pointers` gives pointer arguments fresh allocations and `Case.nullable` lets them be null too.

`run_engine` hands the same cases to libFuzzer: build the program with `-sanitize address,fuzzer` ([sanitizers](../targets/sanitizers.md)) and it starts the engine itself. The standard library is fuzzed with a driver that writes the case table for every exported procedure of a module; see [testing](../maintainers/tools/testing.md).
