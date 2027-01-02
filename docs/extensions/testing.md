# Testing

`Extensions/Testing` is a unit test library in which a test is a procedure with a `@test` note, checks either report and carry on (`expect*`) or report and return (`require*`), and each test runs under an allocator that fails it on a leak or bad free. It also has subtests, snapshots and property tests. [`jacket test`](../tools/jacket-test.md) finds the tests, builds them once and runs each in its own process. This file in `tests/`, with one check wrong on purpose:

```jai fragment
#import "Basic";
#import "String";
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

Parse :: struct { text: string; want: s64; }
PARSE :: Parse.[.{ "1", 1 }, .{ "-7", -7 }];

parses :: (text: string, want: s64) {
    expect_equal(string_to_int(text), want);
} @test @cases(PARSE)

reversing_twice_is_the_identity :: (items: [] s64) {
    copy: [..] s64;
    copy.allocator = temp;
    for < items array_add(*copy, it);
    for < copy  expect_equal(it, items[copy.count - 1 - it_index]);
} @test @property

one_off :: () {
    expect_equal(2 + 2, 5);
} @test
```

gives this from `jacket test`, the list of tests and times omitted:

```text
one_off  tests/a.jai:31 (FAIL)
  tests/a.jai:32:
    got:  4
    want: 5
    32 | expect_equal(2 + 2, 5);
  rerun: jacket test --exact 'one_off'
```

A test is a file-level procedure with `@test` after its body, and it takes nothing, a `*Test` or the arguments of its `@cases` or `@property`. Where tests live, how to run and filter them, and notes such as `@timeout` and `@should_fail` are covered by [`jacket test`](../tools/jacket-test.md#writing-tests). This page is about what goes inside a test.

## Checks, cases, snapshots and the test program

The checks are `expect`, `expect_equal`, `expect_near`, `expect_null`, `expect_not_null`, `assert_that` and `expect_snapshot`. Each reports at its own line and returns whether it held. To return from the test on failure, use `require`, `require_equal`, `require_near`, `require_not_null` or `require_that`.

`expect` and `require` format their message like `print` when given arguments (`expect(ok, "row %", row)`), and `expect_equal` of an enum takes a bare member name (`expect_equal(state, .WAITING)`). `expect_equal` compares numbers by value, strings by bytes, arrays and structs element by element and pointers by address, and a failure shows where the two first differ.

A `*Test` has `log`, shown on failure, `skip` and `fail`, `temp_dir` for a scratch folder, `cleanup(callback, data)`, run in the context the test started with so a body that sets `context.allocator` doesn't affect it, and `run(t, name, body)` for a subtest, which `jacket test parses/-7` can run alone.

A matcher describes the value `assert_that` (or `require_that`, which returns from the caller) wants, and a failure reads `expected 4 to be greater than 5`:

| Matcher | Holds when the value |
| --- | --- |
| `is(x)` | equals `x` |
| `greater_than(x)`, `at_least(x)`, `less_than(x)`, `at_most(x)`, `between(low, high)` | compares that way |
| `near(x, tolerance)` | is within `tolerance` of `x` |
| `contains(part)`, `starts_with(prefix)`, `ends_with(suffix)` | holds that substring or element |
| `is_empty()`, `has_length(n)` | has no elements, or exactly `n` |
| `has_item(m)`, `each(m)` | has one element, or only elements, that match `m` |
| `is_null()`, `not_null()`, `is_true()`, `is_false()` | is that |
| `of_type(T)` | has type `T` |
| `not(m)`, `all_of(..)`, `any_of(..)` | composes matchers |

```jai fragment
#import "Basic";
#import "Extensions/Testing";

checks_the_list :: () {
    values := s32.[1, 2, 3];
    assert_that(values, all_of(has_length(3), has_item(is(2)), not(is_empty())));
} @test
```

## Cases, snapshots and properties

`@cases(LIST)` runs a test once per entry as a subtest, spreading a struct entry over the arguments. The list must be reachable from file level, and the note is written on one line, so give a long table a name. `all_values(T)` lists an enum's members, and `run_cases` does the same from code.

`expect_snapshot(t, value, name = "")` compares a value's printed form with a saved file. A missing or different snapshot fails the test, and [`jacket test`](../tools/jacket-test.md#snapshots) reviews and accepts them. Pointers print as `<pointer>`, so keep them out of the value.

`@property` runs the procedure on 100 generated arguments (`@property(500)` for more). It passes when the checks hold, or when a `bool` procedure returns true, and `assume(condition)` discards a trial. A failing input is shrunk to a small counterexample and reported with a rerun line carrying the seed (`jacket test --seed N`), and a seed gives the same inputs on every OS.

The generator handles numbers, bools, strings, enums, arrays, structs, pointers, tagged unions and recursive types such as lists and trees. A union without a tag that holds pointers, strings or slices needs `@generate(NAME)`, which names a procedure `(rng: *Rng) -> T` that replaces the built-in values for `T`. It draws from `rng_u64`, `rng_below`, `rng_range`, `rng_chance`, `rng_unit` and `rng.size`, what it allocates lasts for the trial, and its values aren't shrunk. Properties don't combine with `@cases` or use subtests.

## Memory, compile time and large inputs

Each test runs with a tracking `context.allocator`. Memory still allocated at the end fails the test at the line that allocated it, and freeing a block the allocator doesn't own fails at the first one. `@allow_leaks` turns leak reports off. Temporary storage is reset for each test, and memory from other allocators isn't tracked.

`@compile_time` after `@test` runs the procedure in the compiler, for code meant for a `#run`. Failures are reported like any other, but a crash other than an `assert` stops the build, and leaks aren't tracked.

A test that decodes every prefix of an input costs time that grows with the square of its size. `sampled_cut(length, count)` says whether to try a prefix: all of them for an input under about 200 bytes, and for a larger one the first and last 32 and about 97 evenly spaced ones between (the `edge` and `samples` arguments change those numbers):

```jai fragment
#import "Basic";
#import "Extensions/Testing";

try_every_cut :: (bytes: [] u8) {
    for length: 0..bytes.count - 1 {
        if !sampled_cut(length, bytes.count) continue;

        // decode `slice` of `bytes` up to `length` here
    }
}
```

## Test-only code

`TESTING` is true when `jacket test` or `jacket bench` compiles the program and false otherwise, so `#if TESTING { ... }` holds checks and helpers that a normal build leaves out:

```jai fragment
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

It's a program parameter of the module, so a program can set it with `#import "Extensions/Testing"()(TESTING = true)`.

## Running without `jacket test`

A program can run a list of its own with `run_tests(.[.{ "adds up", adds_up }])`, and so can a test. [`jacket test`](../tools/jacket-test.md#running) also runs the `jai` examples in doc comments as [doc tests](../tools/jacket-test.md#doc-tests).
