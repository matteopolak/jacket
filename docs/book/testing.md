# Testing

The calculator's module already has three `#assert` lines that run it during compilation. They're good at stopping a build over something fundamental, but the first failure ends the build, they can't look at temporary files or time out, and nobody wants a hundred of them in `module.jai`. For the rest there's `jacket test`.

## A first test

A test is a procedure with a `@test` note after its body. Test files go in a `tests` folder next to the code, and import the library the way any user of it would:

```jai fragment program=../examples/calc-library/calc/tests/evaluate.jai
#import "Basic";
#import "Extensions/Testing";
#import "calc";

multiplies_before_adding :: () {
    push_allocator(temp);
    value, error := calculate("2 + 3 * 4", .[], .[]);
    expect_equal(value, 14.0);
    expect_equal(error, "");
} @test
```

There's no list of tests to maintain and no `main`. The runner finds the notes, builds all the test files into one program and runs each test in a process of its own, so a crash takes down one result and not the rest:

```console cwd=../examples/calc-library/calc
$ jacket test
❯ calc  test · 9 tests · 10 threads
  ✓ compile_fail/wrong_type      41 ms
  ✓ adding_agrees_with_jai       49 ms
  ✓ evaluates                    50 ms
  ✓ multiplies_before_adding     46 ms
  ✓ points_at_the_mistake        49 ms
  ✓ says_what_it_expected        46 ms
  ✓ session                      150 ms
  ✓ doc: calc.calculate#1        150 ms
  ✓ doc: calc#1                  150 ms
✓ 9 passed in 0.15 s
```

`expect_equal` reports a mismatch and lets the test carry on. Where the rest of the test makes no sense after a failure, `require_equal` returns instead, and every check comes in both forms. A test that takes a `*Test` can also `log` lines that are shown only if it fails, and `assert_that` takes a description of the value you want:

```jai fragment program=../examples/calc-library/calc/tests/evaluate.jai
says_what_it_expected :: (t: *Test) {
    push_allocator(temp);
    _, error := calculate("2 * (3 +", .[], .[]);
    log(t, "%", error);
    assert_that(error, ends_with("expected a number"));
} @test
```

## Failures and leaks

Those tests begin with `push_allocator(temp)` for a reason. Each test runs with an allocator that keeps track of what it hands out, and anything still live at the end fails the test. Here is a wrong expectation, and next to it a test that evaluates a line with the default allocator:

```jai fragment program=../examples/testing/broken/tests/wrong.jai
forgets_to_free :: () {
    value := calculate("1 + 2", .[], .[]);
    expect_equal(value, 3.0);
} @test
```

```console cwd=../examples/testing/broken fails
$ jacket test
❯ broken  test · 2 tests · 10 threads
  × rounds_down                  47 ms
  × forgets_to_free              50 ms
× 0 passed · 2 failed in 0.05 s

rounds_down  tests/wrong.jai:5 (FAIL)
  tests/wrong.jai:7:
    got:  3.5
    want: 3
    7 | expect_equal(calculate("7 / 2", .[], .[]), 3.0);
  rerun: jacket test --exact 'rounds_down'


forgets_to_free  tests/wrong.jai:10 (FAIL)
  ../../calc-library/calc/parse.jai:181:
    leaked 64 bytes in 3 allocations made here in make
    181 | node := New(T);
  ../../calc-library/calc/tokenize.jai:82:
    leaked 256 bytes in 1 allocation made here in tokenize
    82 | array_add(*tokens, token);
  rerun: jacket test --exact 'forgets_to_free'
```

The arithmetic in the second test is right. It fails because the tokens and nodes are never freed, and the report names the lines that allocated them, which is the leak from [the memory chapter](memory.md) caught by a tool this time. Note that the literal is `3.0`: comparing a `float64` with an integer literal reports a mismatch.

## Many inputs

A table of inputs and answers doesn't need a test per row. `@cases` runs one procedure once per entry, spreading a struct's members over the parameters:

```jai fragment program=../examples/calc-library/calc/tests/evaluate.jai
LINES :: Line.[
    .{ "10 / 4", 2.5 },
    .{ "2 ^ 3 ^ 2", 512 },
    .{ "max(1, 9, 4) - 1", 8 },
];

evaluates :: (source: string, value: float64) {
    push_allocator(temp);
    expect_equal(calculate(source, .[], .[]), value);
} @test @cases(LINES)
```

With `@property` the runner makes up the arguments, a hundred sets by default. You write down something that ought to hold for any input, and a failing one is shrunk to the smallest it can find:

```jai fragment program=../examples/calc-library/calc/tests/evaluate.jai
adding_agrees_with_jai :: (a: u16, b: u16) {
    push_allocator(temp);
    expect_equal(calculate(tprint("% + %", a, b), .[], .[]), cast(float64) a + cast(float64) b);
} @test @property
```

## Options

Other notes after a test change how it runs: `@timeout(5)`, `@only(.LINUX,.MACOS)`, `@should_fail`, `@xfail` for a bug you know about, and `@allow_leaks` when a leak is intended. The [reference](../tools/jacket-test.md#writing-tests) has the full list.

## Running tests

With no arguments, `jacket test` runs everything. Words after it pick tests by name, and a few flags cover most of the day:

```sh
jacket test evaluates            # tests whose name contains "evaluates"
jacket test --exact evaluates    # that one only
jacket test --list               # show what there is, run nothing
jacket test --interp             # run in the compiler's interpreter, no linking
jacket test --watch              # run again when a file changes
jacket test --coverage           # report which lines ran
```

A failure prints the `rerun:` command for just that test, with the random seed where one was used.

## Checking a whole program

Some things are easier to test from outside, by running a program and comparing what it prints. A file in `tests` that ends with the expected output is this kind of test, and needs no testing module:

```jai fragment program=../examples/calc-library/calc/tests/session.jai
//= stdout
//| $1 = 42
//| $2 = 10.5
//|   $3
//|   ^^ no result with that number
```

The program above it evaluates three lines and prints the results. You don't have to type the block: `jacket test --accept` writes what the program printed, and it's your job to read it before committing.

### Code that must not compile

A file in `tests/compile_fail` passes when the compiler rejects it with exactly the recorded diagnostics, which is how you pin down the errors your types are supposed to produce. This one records what happens when a caller passes a number for the line:

```jai fragment program=../examples/calc-library/calc/tests/compile_fail/wrong_type.jai
main :: () {
    calculate(42, .[], .[]);
}
```

## Snapshots

`expect_snapshot` is the same idea inside a unit test. It stores the printed form of a value in `tests/__snapshots__` and fails when a later run produces something different, which suits output that's tedious to write by hand, such as the calculator's pointer to a mistake:

```jai fragment program=../examples/calc-library/calc/tests/evaluate.jai
points_at_the_mistake :: (t: *Test) {
    push_allocator(temp);
    _, error := calculate("depth + 1", .[], .[]);
    expect_snapshot(t, error);
} @test
```

On the first run there's nothing to compare with, so the test fails and leaves a `.snap.new` file. `jacket test --review` shows each difference, and `--accept` keeps them.

## Doc tests

The `jai` blocks in a library's doc comments are tests too, which you can see in the two `doc:` lines of the output above. Examples that aren't run have a habit of going stale. `calculate` has this one:

```jai fragment program=../examples/calc-library/calc/module.jai
// width := Variable.{ "width", 12 };
// area, error := calculate("width * 2", .[width], .[]);
// assert(area == 24 && !error);
```

Each block is compiled as a small program that imports `Basic` and your library, with the lines as the body of `main`. Words after `jai` on the opening fence change that: `no_run` only type checks it, `compile_fail` requires an error, `should_fail` requires the program to fail, and `ignore` leaves it alone.

[jacket test](../tools/jacket-test.md) covers the settings under `[test]`, output formats, running on other targets and splitting a run across machines, and [Testing](../extensions/testing.md) lists every check and matcher.
