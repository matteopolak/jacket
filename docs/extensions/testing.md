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

A test is a file-level procedure taking nothing, a `*Test` or the arguments of its `@cases` or `@property`, with `@test` after the body. Further notes set options: `@timeout(5)`, `@only(.LINUX,.MACOS)`, `@should_fail`, `@xfail` and `@allow_leaks` ([writing tests](../tools/jacket-test.md#writing-tests)); a note ends at the first space, so quote one that has spaces: `@"should_fail(\"two words\")"`.

## Checks, cases, snapshots and the test program

`expect`, `expect_equal`, `expect_near`, `expect_null`, `expect_not_null`, `assert_that` and `expect_snapshot` report at their own line and return whether they held, and each `require_` form also returns from the caller. `expect` and `require` format their message like `print` when given arguments (`expect(ok, "row %", row)`) and show it as it is otherwise, and `expect_equal` of an enum takes a bare member name (`expect_equal(state, .WAITING)`). `expect_equal` compares numbers by value (integer against float without rounding either), strings by bytes, arrays and structs element by element and pointers by address, and shows the first differing byte, a line diff for multi-line strings, the differing indexes or the path of the first differing member.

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

`@cases(LIST)` runs a test once per entry as a subtest, spreading struct entries over the arguments and naming each by its values joined with `,`; the list must be reachable from file level and can't contain spaces, so give a table a name. `all_values(T)` lists an enum's members and `run_cases` does the same by hand.

`expect_snapshot(t, value, name = "")` compares a value's printed form with `tests/__snapshots__/<file>/<test>.snap`. A missing one fails and writes `.snap.new`, `jacket test --accept` keeps new and changed snapshots and `--review` shows diffs. Pointers print as `<pointer>`, so keep them out, commit `.snap` files and ignore `*.snap.new`.

`@property` runs the procedure on 100 generated arguments (`@property(500)` for more): integers, floats, bools, strings, enums, arrays, structs of those and pointers to them. A type may reach itself, as a list node or a tree does: a trial makes at most 100 such inner values, and fewer in early trials. A union gets one member, and a tagged union its tag; a union without a tag that holds pointers, strings or slices needs `@generate`. It passes when the checks hold, or when a `bool` procedure returns true, and `assume(condition)` discards a trial. Each run gets its own copy of the arguments, strings and arrays included, so a property may change them in place. A failing input is shrunk to the smallest counterexample, with a rerun line carrying the seed (`jacket test --seed N`), and a seed makes the same inputs on every OS and mode. `@generate(NAME)` names a procedure `(rng: *Rng) -> T` that replaces the built-in values for `T`, using `rng_u64`, `rng_below`, `rng_range`, `rng_chance`, `rng_unit` and `rng.size`; its values aren't shrunk and what it allocates lives in temporary storage for the trial. Properties don't combine with `@cases` or use subtests.

## Compile time, memory and sweeps

`@compile_time` after `@test` runs the procedure in the compiler, for code meant for a `#run`. The Discovery plugin runs these while building and replays their reports, so failures are ordinary `FAIL`s, though a crash other than an `assert` stops the build, there's no leak tracking and `--interp` runs them in every interpreter process.

Each test's `context.allocator` tracks: anything live at the end fails at the line that allocated it, found by walking the stack to the first frame outside the standard library (files under a library's `tests/` folder count as yours), and freeing a block it doesn't own fails at the first one. `@allow_leaks` turns leak reports off, temporary storage is reset per test and other allocators' memory isn't tracked. A program without `jacket test` runs a list of its own with `run_tests(.[.{ "adds up", adds_up }])`, and so may a test: the inner list leaves the outer test's temporary strings and assertion handler as they were.

A test that decodes every prefix of an input repeats the work once per byte, so its cost grows with the square of the size. `sampled_cut(length, count)` says whether to try a prefix: every length of an input under about 200 bytes, and for a larger one the first and last 32 lengths and about 97 evenly spaced cuts between (`edge` and `samples` change those):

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

## Test-only code and the test program

`jacket test` also runs the `jai` examples in doc comments through this module ([doc tests](../tools/jacket-test.md#doc-tests)), and a failed `assert`, a crash or an `exit` ends the test's process, `jacket test` reporting what it wrote and starting a fresh one for the rest.

`TESTING` is true when `jacket test` or `jacket bench` compiles the program and false otherwise, so `#if TESTING { ... }` adds checks or helpers only tests need that a normal build doesn't compile, and the editor shows an untaken arm as inactive rather than dead:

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

It's set as a program parameter of this module (`#import "Extensions/Testing"()(TESTING = true)`), so a program can set it the same way.

The Discovery plugin (`Discovery/module.jai`, run as `+Extensions/Testing/Discovery`) collects `@test` and `@bench` procedures after type checking and adds a table and the entry point `__jacket_test_main`, which calls `run_registered_tests` instead of your `main`. Run by hand the program runs everything and prints a summary, `--list` names the cases and `--run NAME...` reports to `jacket test`, the protocol being in [how a test run works](../tools/jacket-test.md#how-a-test-run-works). The module needs `Basic`, `Compiler`, `File`, `String` and jaic's plugin support (`add_build_string`).
