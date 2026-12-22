# Testing

`Extensions/Testing` is a unit-test library for Jai code. A test is a procedure with a `@test` note. Checks either report and carry on (`expect*`) or report and return (`require*`). It also has subtests, snapshots, property tests, and a per-test allocator that fails a test on a leak or bad free. [`jacket test`](../tools/jacket-test.md) finds the tests, builds them once and runs each in its own process.

```jai
#import "Basic";
#import "Extensions/Testing";

parses_numbers :: () {
    value, ok := string_to_int("42");
    require(ok);
    expect_equal(value, 42);
} @test

splits_on_commas :: (t: *Test) {
    parts := split("a,b,c", ",",, temp);
    expect_equal(parts, string.["a", "b", "c"]);
    log(t, "parts: %", parts);
} @test @timeout(5)
```

A test is a file-level procedure that takes nothing, a `*Test`, or the arguments of its `@cases` or `@property`. `@test` goes after its body.

Further notes set options for `jacket test`: `@timeout(5)`, `@only(.LINUX,.MACOS)`, `@should_fail`, `@xfail` and `@allow_leaks` (see [jacket test](../tools/jacket-test.md#writing-tests)). A note ends at the first space, so quote a note that has spaces: `@"should_fail(\"two words\")"`.

## Checks, cases, snapshots and the test program

### Checks

Checks report at the line they are written on and return whether they held: `expect`, `expect_equal`, `expect_near`, `expect_null`, `expect_not_null`, `assert_that` and `expect_snapshot`. Each `require_` form also returns from the calling procedure.

`expect_equal` compares numbers by value (an integer and a float without rounding either), strings by bytes, arrays and structs element by element, and pointers by address. A failure shows the first differing byte, a line diff for multi-line strings, the differing indexes, or the path of the first differing member.

### Subtests with `*Test`

`*Test` has these members:

- `log` shows its text on failure.
- `skip` and `fail` end or fail the test.
- `temp_dir` gives a scratch folder.
- `cleanup(callback, data)` registers a cleanup. Cleanups run in the context the test started with, so a body that sets `context.allocator` does not affect them.
- `run(t, name, body)` runs a subtest.

`jacket test parses_each_case/-7` runs one subtest.

### Cases

`@cases(LIST)` runs a test once per list entry as a subtest. Struct entries are spread over the arguments, and names are the values joined with `,`. The list must be reachable from file level and cannot contain spaces, so give a table a name. `all_values(T)` lists an enum's members. `run_cases` does the same by hand.

```jai
Parse :: struct { text: string; want: s64; }
PARSE :: Parse.[.{ "1", 1 }, .{ "-7", -7 }];

parses :: (text: string, want: s64) {
    expect_equal(string_to_int(text), want);
} @test @cases(PARSE)
```

### Snapshots

`expect_snapshot(t, value, name = "")` compares the printed form of a value with a file under `tests/__snapshots__/<file>/<test>.snap`.

- A missing snapshot fails the test and writes `.snap.new`.
- `jacket test --accept` keeps new and changed snapshots. `--review` shows diffs.
- Pointers print as `<pointer>`, so keep them out of snapshotted values.
- Commit `.snap` files and ignore `*.snap.new`.

### Property tests

`@property` runs the procedure on generated arguments, 100 times by default (`@property(500)` for more). Arguments can be integers, floats, bools, strings, enums, arrays, structs of those, and pointers to them.

A property passes when its checks hold, or when it returns true if it returns a `bool`. `assume(condition)` discards a trial. A failing input is shrunk, and the report gives the smallest counterexample and a rerun line with the seed (`jacket test --seed N`). The same seed makes the same inputs on every OS and mode.

```jai
reversing_twice_is_the_identity :: (items: [] s64) {
    expect_equal(reversed(reversed(items)), items);
} @test @property
```

### Custom generators

`@generate(NAME)` names a procedure `(rng: *Rng) -> T` that replaces the built-in values for type `T`. `Rng` has `rng_u64`, `rng_below`, `rng_range`, `rng_chance`, `rng_unit` and `rng.size`. Custom values are not shrunk. Whatever a generator allocates lives in temporary storage for the trial, so the property neither frees nor leaks it.

Properties do not combine with `@cases` and cannot use subtests.

### Compile-time tests

`@compile_time` after `@test` runs the procedure inside the compiler, for code meant to run in a `#run`.

- The Discovery plugin runs these tests while the tests are built and replays what they reported, so failures are ordinary `FAIL`s.
- A crash that is not an `assert` stops the build.
- There is no leak tracking.
- `--interp` runs them in every interpreter process.

### Memory

Each test runs with a tracking allocator as `context.allocator`. Anything still live at the end fails at the line that allocated it. Freeing a block the allocator does not own fails at the first such free.

To find the line, the allocator walks the stack to the first frame outside the standard library, however deep the library's own calls go, and stores that frame with the allocation. Files under a `tests/` folder of the library count as yours.

`@allow_leaks` turns leak reports off. Temporary storage is reset per test. Memory from other allocators is not tracked.

### Truncation sweeps

A test that decodes every prefix of an input repeats the work once per byte, so its cost grows with the square of the input's size. `sampled_cut(length, count)` says whether to try the prefix of `length` bytes of a `count`-byte input: every length of an input under about 200 bytes, and for a larger one its first and last 32 lengths and about 97 evenly spaced cuts between (`edge` and `samples` change those).

```jai,no_run
#import "Basic";
#import "Extensions/Testing";

try_every_cut :: (bytes: [] u8) {
    for length: 0..bytes.count - 1 {
        if !sampled_cut(length, bytes.count) continue;

        // decode `slice` of `bytes` up to `length` here
    }
}
```

### Doc tests and crashes

`jacket test` also runs the `jai` examples in doc comments through this module ([doc tests](../tools/jacket-test.md#doc-tests)).

A failed `assert`, a crash or an `exit` ends the test's process. `jacket test` reports from what the process wrote and starts a fresh process for the remaining tests.

### Code for tests only

`TESTING` is true when `jacket test` or `jacket bench` compiles the program and false in every other build. `#if TESTING { ... }` adds checks or helpers that only tests need, and a normal build does not compile them. The editor shows an untaken `#if TESTING` arm as inactive, not as dead code.

```jai,no_run
#import "Basic";
#import "Extensions/Testing";

#if TESTING {
    assert_invariants :: (items: [] int) {
        for items assert(it >= 0);
    }
}

push :: (items: *[..] int, value: int) {
    array_add(items, value);
    #if TESTING assert_invariants(items.*);
}
```

`jacket test` sets it as a program parameter of this module (`#import "Extensions/Testing"()(TESTING = true)`), so a program can set it the same way.

### The test program

The Discovery plugin (`Discovery/module.jai`, run as `+Extensions/Testing/Discovery`) collects `@test` and `@bench` procedures after type checking. It adds a table and an entry point, `__jacket_test_main`, that calls `run_tests`; the program's own `main` is not called.

Run by hand, the program runs everything and prints a summary. `--list` names the cases and `--run NAME...` reports to `jacket test`. The protocol is in [jacket test](../tools/jacket-test.md#how-a-test-run-works).

## Requirements

`Basic`, `Compiler`, `File`, `String`, and jaic's plugin support (`add_build_string`).
