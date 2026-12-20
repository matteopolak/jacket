# Testing

`slugify` from [Projects](projects.md) looks right, but the only way to know is to run it on titles and compare the results, and to do that again after every change. Tests are procedures with a `@test` note. `jacket test` finds them, builds them once and runs each in its own process, in parallel, so one test that crashes can't take the others with it.

## A first test

Here is the library again, as [Projects](projects.md) left it:

```jai fragment program=../examples/testing/slugs/module.jai
#import "Basic";

// Turns a title into a URL slug: lowercase words joined by `-`.
//
// ```jai
// assert(slugify("Hello, World!") == "hello-world");
// ```
//
// - title: the text to convert.
slugify :: (title: string) -> string {
    builder: String_Builder;
    pending_dash := false;

    for title {
        c := it;
        if c >= #char "A" && c <= #char "Z" c += 32;

        if (c >= #char "a" && c <= #char "z") || (c >= #char "0" && c <= #char "9") {
            if pending_dash && builder_string_length(*builder) > 0 append(*builder, "-");
            pending_dash = false;
            append(*builder, string.{ 1, *c });
        } else {
            pending_dash = true;
        }
    }

    return builder_to_string(*builder);
}
```

Put tests in `tests/`:

```jai fragment program=../examples/testing/slugs/tests/slugify.jai
#import "Basic";
#import "Extensions/Testing";
#import "slugs";

lowercases_and_joins :: () {
    got := slugify("Hello World");
    defer free(got);
    expect_equal(got, "hello-world");
} @test

drops_punctuation :: (t: *Test) {
    got := slugify("Rock & Roll!");
    defer free(got);
    log(t, "slug: %", got);
    expect_equal(got, "rock-roll");
} @test

keeps_digits :: () {
    got := slugify("Top 10 Tips");
    defer free(got);
    assert_that(got, starts_with("top-10"));
} @test
```

```console cwd=../examples/testing/slugs
$ jacket test
❯ slugs  test · 4 tests · 1 threads
  ✓ lowercases_and_joins         60 ms
  ✓ drops_punctuation            1.4 ms
  ✓ keeps_digits                 1.2 ms
  ✓ doc: slugs.slugify#1         123 ms
✓ 4 passed in 0.19 s
```

The fourth test is the example in the doc comment; see [Doc tests](#doc-tests).

Each test runs with a tracking allocator, so a test that allocates and doesn't free fails. Drop the `defer free(got)` lines above and all three fail:

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact lowercases_and_joins
❯ slugs  test · 1 test · 1 threads
  × lowercases_and_joins         64 ms
× 0 passed · 1 failed in 0.07 s

lowercases_and_joins  tests/leaks.jai:5 (FAIL)
  module.jai:27:
    leaked 11 bytes in 1 allocation made here in slugify
    27 | return builder_to_string(*builder);
  rerun: jacket test --exact 'lowercases_and_joins'
```

Put `@allow_leaks` after the body to turn the check off for one test.

The same layout works for a program. With `main.jai` and `math.jai` in the project folder, `tests/math.jai` can `#load "../math.jai";` and test `double` directly. For a project that keeps its modules in a folder, set `import-path = ["src"]` under `[project]` in `jacket.toml` and the tests can `#import` them by name.

## Writing tests

A test is a procedure at file level with `@test` after its body. It takes nothing, or a `*Test` when it wants `log`, `skip`, `temp_dir` or subtests. The procedure's name is the test's name.

Checks come in two kinds. `expect*` reports a failure and lets the test go on. `require*` reports it and returns from the test, for when the rest can't work without it.

| Check | Holds when |
| --- | --- |
| `expect(condition, message)` | `condition` is true |
| `expect_equal(got, want)` | equal by value: numbers by value, strings by bytes, arrays and structs member by member |
| `expect_near(got, want, tolerance)` | floats are within `tolerance` |
| `expect_null(p)`, `expect_not_null(p)` | a pointer is / isn't null |
| `assert_that(value, matcher)` | the value satisfies the matcher |
| `expect_snapshot(t, value)` | the value matches its stored snapshot |
| `require`, `require_equal`, `require_near`, `require_not_null`, `require_that` | as above, then return |

A failure reports the line and what differed:

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact breaks_on_purpose
❯ slugs  test · 1 test · 1 threads
  × breaks_on_purpose            78 ms
× 0 passed · 1 failed in 0.08 s

breaks_on_purpose  tests/more.jai:5 (FAIL)
  tests/more.jai:8:
    got:  "one-two"
    want: "one_two"
              ^ first difference at byte 3
    8 | expect_equal(got, "one_two");
  rerun: jacket test --exact 'breaks_on_purpose'
```

### Matchers

`assert_that(value, matcher)` takes a matcher and reports what it expected:

```jai fragment
assert_that(count, is(3));
assert_that(name, all_of(starts_with("jac"), has_length(6)));
assert_that(ports, has_item(between(8000, 8999)));
require_that(users, each(not_null()));
```

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact bad_matcher
❯ slugs  test · 1 test · 1 threads
  × bad_matcher                  68 ms
× 0 passed · 1 failed in 0.13 s

bad_matcher  tests/fails.jai:5 (FAIL)
  tests/fails.jai:8:
    expected "top-ten" to have length 5
    8 | assert_that(got, all_of(starts_with("top"), has_length(5)));
  rerun: jacket test --exact 'bad_matcher'
```

| Matcher | Holds when |
| --- | --- |
| `is(want)` | equal, as `expect_equal` compares |
| `not(m)`, `all_of(m...)`, `any_of(m...)` | `m` doesn't hold / all hold / one holds |
| `greater_than(v)`, `at_least(v)`, `less_than(v)`, `at_most(v)` | the value orders that way against `v` |
| `between(low, high)` | `low <= value <= high` |
| `near(want, tolerance)` | within tolerance |
| `contains(part)` | a string has the substring, or an array the element |
| `starts_with(x)`, `ends_with(x)` | a string or array begins / ends with `x` |
| `is_empty()`, `has_length(n)` | a string or array has no / `n` elements |
| `has_item(m)`, `each(m)` | some / every element matches `m` |
| `is_null()`, `not_null()` | a pointer is / isn't null |
| `is_true()`, `is_false()` | a `bool` has that value |
| `of_type(T)` | the value's type is exactly `T` |

### Output, files and cleanup

`log(t, "step % of %", 1, 3)` prints a line that `jacket test` shows only when the test fails. `temp_dir(t)` is a fresh folder for the test's files; it is deleted after a pass and kept, with its path printed, after a failure. `cleanup(t, callback, data)` runs `callback(data)` when the test ends. `skip(t, "reason")` ends the test as skipped.

### Many inputs

`@cases(LIST)` runs a test once per entry, each as a subtest named after its values. A struct entry is spread over the arguments. The list is a constant at file level whose name has no spaces:

```jai fragment
Case :: struct {
    title: string;
    want: string;
}

TITLES :: Case.[
    .{ "Hello World", "hello-world" },
    .{ "  padded  ", "padded" },
    .{ "A--B", "a-b" },
];

slugifies :: (title: string, want: string) {
    got := slugify(title);
    defer free(got);
    expect_equal(got, want);
} @test @cases(TITLES)
```

```console cwd=../examples/testing/more/slugs
$ jacket test --list slugifies
  root       . (library)
slugifies: test
slugifies/Hello World,hello-world: subtest
slugifies/  padded  ,padded: subtest
slugifies/A--B,a-b: subtest
```

Run one case with `jacket test --exact 'slugifies/A--B,a-b'`. A failure inside a case shows which one:

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact bad_case
❯ slugs  test · 1 test · 1 threads
  × bad_case                     65 ms
× 0 passed · 1 failed in 0.07 s

bad_case  tests/fails.jai:13 (FAIL)
  tests/fails.jai:14 (in bad_case/1):
    got:  1
    want: 3
    14 | expect_equal(n * n, n + 2);
  tests/fails.jai:14 (in bad_case/3):
    got:  9
    want: 5
    14 | expect_equal(n * n, n + 2);
  failed subtests: bad_case/1, bad_case/3
  rerun: jacket test --exact 'bad_case/1' 'bad_case/3'
```

`@property` runs a test on generated arguments, 100 times by default (`@property(500)`). Integers, floats, bools, strings, enums, arrays and structs of those all work:

```jai fragment
has_no_uppercase :: (title: string) {
    got := slugify(title);
    defer free(got);
    for 0..got.count - 1 expect(got[it] < #char "A" || got[it] > #char "Z");
} @test @property
```

A failing input is shrunk to a small one, and the report gives the seed:

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact bad_property --seed 873921072
❯ slugs  test · 1 test · 1 threads
  × bad_property                 69 ms
× 0 passed · 1 failed in 0.07 s

bad_property  tests/fails.jai:17 (FAIL)
  tests/fails.jai:17:
    property failed on trial 3 (seed 873921072)
    counterexample: bad_property(10)
    shrunk from:    bad_property(141) in 6 steps
    rerun: jacket test --seed 873921072 --exact 'bad_property'
    17 | bad_property :: (n: u8) {
  tests/fails.jai:18:
    expected true, got false
    18 | expect(n < 10);
  rerun: jacket test --exact 'bad_property'
```

`--seed N` replays the same inputs on any machine. Without it, one seed is drawn per run. `assume(condition)` discards a trial that doesn't suit the test, and `@generate(NAME)` points at a `(rng: *Rng) -> T` procedure for values of your own.

### Options

Notes after the body change how a test runs. Spaces inside a note's parentheses work: `@skip_on(.MACOS, reason = "needs a display")` is one note. The `// test:` line below takes them too.

```jai fragment
reads_the_registry :: () {
    // ...
} @test @only(.WINDOWS) @timeout(30)

flaky_on_ci :: () {
    // ...
} @test @retries(2)

known_bug :: () {
    // ...
} @test @xfail(issue_142)
```

| Note | Effect |
| --- | --- |
| `@timeout(N)` | kill the test after N seconds |
| `@slow` | start it first |
| `@serial` | run it alone |
| `@retries(N)` | try again up to N times; a pass on a retry is reported `FLAKY` |
| `@only(.LINUX, .MACOS)` | run only there; `.WINDOWS`, `.WASM`, `.ANDROID`, `.X64`, `.ARM64`, `.INTERP`, `.NATIVE`, `.CHECK` (a `--check-only` run) also work |
| `@skip_on(.WINDOWS,reason="paths")` | skip there |
| `@needs(.NETWORK)` | skip unless run with `--needs network` |
| `@should_fail`, `@should_fail(word)`, `@should_fail("a", "b")` | must fail, with `word` (or any one of the quoted texts) in the message |
| `@xfail`, `@xfail(reason)` | a known failure; reported `XFAIL`, and passing is an error |
| `@exit(N)` | the program must exit with status N |
| `@allow_leaks` | don't fail on leaks |
| `@compile_time` | run inside the compiler, for code meant for `#run` |

A `// test:` line at the top of a file gives the same options to every test in it:

```jai fragment
// test: only(.LINUX, .MACOS) timeout(10)
```

## Running tests

```sh
jacket test                         # everything
jacket test parse split             # names containing parse or split
jacket test --exact lowercases_and_joins
jacket test -E 'module(Sort) and not kind(property)'
jacket test --list                  # names and kinds; runs nothing
jacket test --watch                 # rerun when a .jai file changes
jacket test --fail-fast             # stop after the first failure
jacket test --interp                # in the compiler's interpreter
jacket test -- -O2                  # flags after -- go to the compiler
```

A filter is a part of a name. `--exact` takes whole names, and `name/sub` picks one subtest. `-E` takes an expression of `test(x)`, `module(x)`, `file(glob)` and `kind(k)`, joined with `and`, `or`, `not` and parentheses. `kind` is one of `unit`, `property`, `compile_time`, `snapshot`, `golden`, `compile_fail`, `doc`.

Statuses are `PASS`, `FAIL`, `SKIP`, `TIMEOUT`, `XFAIL`, `XPASS` and `FLAKY`. The exit status is 0 when everything passed or was skipped, 1 when a test failed, and 2 when nothing matched or the tests didn't compile.

`--format json` writes one JSON object per line, and `--junit FILE` writes JUnit XML, for editors and CI. `--coverage` reports which lines the tests ran.

Where `jacket test` looks is set by `[test] paths` in `jacket.toml`, else the nearest folder above the current one with a `tests/` folder or a `module.jai`. All options are in the [command-line reference](../reference/tools.md#testing).

## Golden output

A program that prints, or exits with a status, can be tested without any checks. Put a `.jai` file with a `main` in `tests/` and write the expected output at the end of the file, in comment lines. `//= stdout` opens the expected standard output, and each `//|` line after it is one line of it:

```jai fragment program=../examples/testing/more/slugs/tests/hello.jai
#import "Basic";
#import "slugs";

main :: () {
    slug := slugify("Hello, Golden World");
    defer free(slug);
    print("%\n", slug);
}

//= stdout
//| hello-golden-world
```

The program is built and run alone. It passes when its exit status is 0 and its standard output equals the `//= stdout` section. `//= stderr` checks standard error the same way, and a stream with no section is not compared. `//= exit 3` is the status, for a program that must fail:

```jai fragment program=../examples/testing/more/slugs/tests/exits.jai
#import "Basic";

main :: () {
    print("bad input\n");
    exit(3);
}

//= stdout
//| bad input
//= exit 3
```

A golden test whose program now prints something else fails with the difference. Here `stale.jai` still expects an older slug:

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact stale
❯ slugs  test · 1 test · 1 threads
  × stale                        117 ms
× 0 passed · 1 failed in 0.12 s

stale  tests/stale.jai:1 (FAIL)
  standard output differs from the expected output in stale.jai:
  --- want
  +++ got
  - hello-world
  + hello-golden-world
  stdout:
    hello-golden-world
  rerun: jacket test --exact 'stale'
```

When the output changes on purpose, let `jacket test` rewrite the block instead of editing it by hand:

```sh
jacket test --accept stale
```

`--accept` rewrites the sections that exist, so a new golden test needs one (`//= stdout` alone expects no output). A bare `--accept` rewrites every golden test, so narrow it with a filter.

### Programs that must not compile

A file in `tests/compile_fail/` must fail to type-check, with exactly the diagnostics in its `//= stderr` section:

```jai fragment program=../examples/testing/more/slugs/tests/compile_fail/needs_text.jai
#import "slugs";

main :: () {
    slugify(42);
}
```

```sh
jacket test --accept needs_text     # writes the //= stderr section of needs_text.jai
```

`--accept` is also how to change diagnostics that exist. Without a `//= stderr` section the test fails, and `jacket test --create-missing` adds the section and prints `CREATED` with the file's path.

```console cwd=../examples/testing/more/slugs
$ jacket test --exact compile_fail/needs_text
❯ slugs  test · 1 test · 1 threads
  ✓ compile_fail/needs_text      39 ms
✓ 1 passed in 0.04 s
$ cat tests/compile_fail/needs_text.jai
#import "slugs";

main :: () {
    slugify(42);
}

//= stderr
//| needs_text.jai:4:13: error[call-mismatch]: in call to `slugify`: argument of type `s64` does not match parameter type `string`
//|         slugify(42);
//|                 ^^
//| <more>/slugs/module.jai:10:12: note: `slugify` is declared here
//|     slugify :: (title: string) -> string {
//|                ^^^^^^^^^^^^^^^^^^^^^^^^^
//| help: to turn a number into text, format it: `tprint("%", value)` (from Basic)
//|
```

The folder of the test is written as `$DIR` and the standard library as `$STDLIB` where they appear, so the section is the same on every machine. To check only that a message appears, put `// test: compile_fail("does not match")` at the top of the file and skip the `//= stderr` section.

## Snapshots

`expect_snapshot(t, value)` compares a value, printed one member per line, with a file next to the test:

```jai fragment
snapshot_of_slug :: (t: *Test) {
    got := slugify("Snapshot Me");
    defer free(got);
    expect_snapshot(t, got);
} @test
```

The first run fails and writes the proposed file:

```console cwd=../examples/testing/more/slugs fails
$ jacket test --exact snapshot_of_slug
❯ slugs  test · 1 test · 1 threads
  × snapshot_of_slug             52 ms
× 0 passed · 1 failed in 0.05 s

snapshot_of_slug  tests/more.jai:11 (FAIL)
  tests/more.jai:14:
    there is no snapshot tests/__snapshots__/more/snapshot_of_slug.snap yet
    the new one is in tests/__snapshots__/more/snapshot_of_slug.snap.new; `jacket test --accept` keeps it, `jacket test --review` goes through them
    14 | expect_snapshot(t, got);
  rerun: jacket test --exact 'snapshot_of_slug'
```

`jacket test --accept --exact snapshot_of_slug` keeps it. `jacket test --review` shows each pending change as a diff and asks whether to accept, reject or skip it. Commit the `.snap` files and ignore `*.snap.new`. Give a second snapshot in one test a name: `expect_snapshot(t, value, "color")`. Pointers print as `<pointer>`, so keep them out of snapshotted values.

## Doc tests

Every ```` ```jai ```` block in a doc comment is a test. `slugify` above has one, and it ran as `doc: slugs.slugify#1`. A block that is only statements becomes the body of a procedure that has `Basic` and your library in scope; a block with its own `main` is used as written. A failed `assert` fails the test and shows the line:

```console cwd=../examples/testing/doc-assert/slugs fails
$ jacket test --exact 'doc: slugs.slugify#1'
❯ slugs  test · 1 test · 10 threads
  × doc: slugs.slugify#1         152 ms
× 0 passed · 1 failed in 0.15 s

doc: slugs.slugify#1  module.jai:5 (FAIL)
  module.jai:6:
    assertion failed
    6 | assert(slugify("Hello, World!") == "hello_world");
  rerun: jacket test --exact 'doc: slugs.slugify#1'
```

Add `#import "Extensions/Testing";` to the block to use `expect_equal` and get a readable difference:

```console cwd=../examples/testing/doc-expect/slugs fails
$ jacket test --exact 'doc: slugs.slugify#1'
❯ slugs  test · 1 test · 10 threads
  × doc: slugs.slugify#1         206 ms
× 0 passed · 1 failed in 0.21 s

doc: slugs.slugify#1  module.jai:5 (FAIL)
  module.jai:7:
    got:  "hello-world"
    want: "hello_world"
                ^ first difference at byte 5
    7 | expect_equal(slugify("Hello, World!"), "hello_world");
  rerun: jacket test --exact 'doc: slugs.slugify#1'
```

The words after `jai` choose what is done with the block:

| Fence | The example is |
| --- | --- |
| ```` ```jai ```` | built and run; it must exit 0 |
| ```` ```jai,no_run ```` | only type-checked, for code that needs a file, the network or a device |
| ```` ```jai,compile_fail ```` | expected not to type-check |
| ```` ```jai,should_fail ```` | built and run; it must fail |
| ```` ```jai,ignore ```` | skipped |

`only(linux, macos)`, `skip_on(wasm)`, `needs(network)` and `timeout(5)` also work there, after a comma. To apply a note to every example of a library, put a `// test:` line in a comment of its own after the module docs at the top of `module.jai`, with a blank line on each side:

```jai fragment
// test: skip_on(.WASM, reason = "uses the file system")
```

`jacket test --doc` runs only doc tests and `--no-doc` leaves them out. Writing examples that read well on the documentation site is covered in [Documenting a library](documenting.md).

`jacket test --doc --check-only --os windows` type-checks every example for another OS without building or running anything, so a mistake that only exists there shows up on your machine.

## Which standard library

`jacket test` uses the `stdlib/` of your project if it has one, else the installed standard library. Set `JAIC_STDLIB` to use another.

## Settings

Run-wide defaults live in `jacket.toml`:

```toml
[test]
paths = ["src/**"]    # test roots, folders or patterns
jobs = 8              # tests at a time
timeout = 120         # seconds a test may take; 0 for no limit
retries = 0
fail-fast = false

[test.profile.ci]     # jacket test --profile ci
retries = 2
fail-fast = true
```

Flags win over the profile, and the profile over `[test]`. The same `--profile` picks the [build profile](../tools/build-profiles.md) the tests compile with.

## Related

- [Benchmarking](benchmarking.md) for `@bench`.
- [Testing module reference](../extensions/testing.md) for how checks, cases and properties work inside.
- [jacket test](../tools/jacket-test.md) for how the runner works.
