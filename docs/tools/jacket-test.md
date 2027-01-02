# `jacket test`

`jacket test` runs the tests of a Jai project. It builds a folder's unit tests into one program, runs each test in a process of its own alongside the golden programs and doc examples, and reports them as text, JSON lines or JUnit XML. The [testing chapter](../book/testing.md) teaches writing them, and this page is where you look things up.

```jai fragment
// tests/strings.jai
#import "Basic";
#import "Extensions/Testing";

joins :: () {
    expect_equal(tprint("%-%", "a", "b"), "a-b");
} @Test
```

```sh
jacket test                   # everything
jacket test joins             # tests whose name contains "joins"
jacket test --list            # show what would run
jacket test --watch           # run again when a file changes
```

You write unit tests with the [`Testing` module](../extensions/testing.md); golden and compile-fail files need no module. Every flag is in the [command-line reference](../reference/tools.md#testing).

| Status | Exit | Meaning |
| --- | --- | --- |
| success | 0 | every test passed, was skipped, or failed under `@Xfail` |
| failure | 1 | a test failed |
| error | 2 | nothing matched, the tests did not compile, or the command line or `jacket.toml` was wrong |

## Where tests are

A test root is a folder with a `tests/` directory or a `module.jai`.

| File | Kind of test |
| --- | --- |
| `tests/name.jai` ending in expected output (`//= stdout`, `//= stderr` or `//= exit`) | golden: built and run alone, output compared |
| `tests/compile_fail/name.jai` ending in `//= stderr` | compile-fail: must fail to type-check with those diagnostics |
| a file in a folder below `tests/` ending in expected output | golden (`folder/name`), or compile-fail with `// test: compile_fail` on top |
| every other `tests/*.jai` | unit test file: all are loaded into one program, whose `@Test` procedures are the tests |
| a ```` ```jai ```` block in a library's doc comment | doc test |
| any other `.jai` file in the root with a `@Test` or `@Bench` procedure | tests beside the code |

Anything else below `tests/` is there for the tests to `#load` or `#import`.

### Tests beside the code

A `@Test` or `@Bench` procedure can sit in any `.jai` file of the project, and they are never compiled into the program `jacket build` writes.

- A file inside a library (below a `module.jai`) is tested as part of that module, so its tests see what the library's own files see. The procedure must not be under `#scope_file`.
- Any other file is loaded into the unit program like the files of `tests/`, and has to import what it uses.

The search skips hidden folders, files git ignores, the paths named by `[format] ignore` and `[lint] exclude`, folders with their own `jacket.toml`, and the root's `tests/` and `benches/`.

Since all unit test files make one program, two of them cannot load the same helper file (you get `module-already-loaded`). Put shared helpers in a folder with a `module.jai` and `#import,dir` it from each. Unit tests run in their root's folder, so relative paths are read from there.

### Libraries and projects

For a library (`Name/module.jai` with `Name/tests/`), the parent folder is an import folder, so tests write `#import "Name"`, and only a library has doc tests. For a project with `tests/` beside its code, the `[project] import-path` folders and a `modules` folder in the root are import folders.

### Choosing roots

The roots are the first of these that applies:

1. The `--path DIR` folders.
2. The folders that `[test] paths` in `jacket.toml` names. Inside some of them, only those count, and of nested ones the innermost.
3. The nearest folder between the current one and the project folder that has a `tests/` folder or a `module.jai`.
4. The project folder.

So `jacket test` in `examples/kvdb` tests `kvdb` alone when only `examples/` has a `jacket.toml`. With several roots, test names get the root's folder as a prefix (`Bit_Array::finds_the_first_set`).

A `[test] paths` entry is a folder or a [path pattern](jailint.md#path-patterns), so `libs/**` selects every folder below `libs` that has a `tests/` folder or a `module.jai`, and one with nothing to run stays silent. The search skips hidden folders, `tests/` folders and whatever `[format] ignore` or `[lint] exclude` match. An entry that leads out of the project is an error. `--roots` prints the roots and runs nothing.

## Writing tests

Notes after a unit test's body set its options, and a note's brackets close on the line they open. Names are compared ignoring case and `_`, so `@SkipOn` and `@skip_on` are one note. A golden or compile-fail file takes them from `// test:` lines at the top, as does a unit file that wants one for every test in it:

```jai fragment
// test: only(.LINUX,.MACOS) timeout(10)
```

| Note | Effect |
| --- | --- |
| `@Timeout(N)` | kill after N seconds (0 for no limit); the default is `--timeout`, then `[test] timeout`, then 120 |
| `@Slow` | started first, and gets no `SLOW` line |
| `@Serial` | runs while no other test does |
| `@Cases(LIST)` | runs once per entry, each a subtest ([checks and cases](../extensions/testing.md#checks-cases-snapshots-and-the-test-program)) |
| `@Property`, `@Property(N)` | runs once per generated input, 100 by default; `@Generate(NAME)` supplies the values |
| `@CompileTime` | runs inside the compiler, once per build |
| `@Retries(N)` | retries for this test |
| `@Only(...)` | runs only on these targets |
| `@SkipOn(...)` | skips on any of these targets; `reason = "..."` says why |
| `@Needs(.NETWORK)` | skips unless the run has the capability |
| `@Optional(NAME)` | skips, instead of failing, when an `args` entry uses `${NAME}` and it is unset |
| `@InterpOnly`, `@NativeOnly` | runs only with, or without, `--interp` |
| `@Exit(N)` | the program must exit with status N |
| `@ShouldFail`, `@ShouldFail("text")` | must fail; the failure message or stderr must contain the text (any one of several) |
| `@Xfail`, `@Xfail(reason)` | a known failure; passing is an error |
| `@AllowLeaks` | the tracking allocator reports no leaks |
| `@Args("a", "b $TEMP/x")` | golden: program arguments, where `$TEMP` is a fresh folder, `$DIR` the test's folder and `${NAME}` an environment variable that must be set |
| `@Warns("text")` | golden: the compiler must warn with this text |
| `@CheckOnly` | golden: type-check only, so another target needs no runner |
| `@CompileFail` | file header only: a compile-fail test |

The targets `@Only` and `@SkipOn` take are `.LINUX`, `.MACOS`, `.WINDOWS`, `.WASM`, `.ANDROID`, `.X64`, `.ARM64`, `.INTERP`, `.NATIVE` and `.CHECK` (a `--check-only` run), and every kind you name must match. `mode`, `cpu` and `host` narrow a call, as in `@SkipOn(.WINDOWS, cpu = .ARM64)`; `host` is the CPU `jaic` runs on, for tests whose `#run` code uses that CPU's instructions. Several `@Only(...)` calls must all pass. An unknown note is a warning and ignored.

A run has the capabilities of `--needs` and `JACKET_NEEDS` (comma-separated), or of `[test] needs` when neither is given. Every program the run starts gets the list in `JACKET_NEEDS`, so it can ask `needs_declared("gpu")` from `Extensions/System` and fail when a device the run promised is missing.

### Golden tests

The expected output is the last thing in the file:

```jai fragment
main :: () {
    print("hello\n");
    exit(3);
}

//= stdout
//| hello
//= exit 3
```

| Line | Meaning |
| --- | --- |
| `//= stdout`, `//= stderr` | opens the expected output of that stream; its lines follow as `//|` |
| `//= exit CODE` | the exit status (0 when the line is absent) |
| `//\ no newline` | after the last `//|` line: the output does not end with a newline |

A stream with no section is not checked, and a section with no lines expects nothing. Write a line after `//| ` and an empty one as `//|`. Escape a backslash as `\\`, control characters other than a tab as `\xNN`, and trailing spaces and tabs as `\x20` and `\x09`, so that editors trimming lines change nothing. Naming a stream twice accepts either output, for results that depend on the machine. A malformed block fails the test with its line.

A program that must fault at run time is a golden test with `// test: should_fail("text")` and an empty `//= stdout`. A golden program without `main` is only type-checked, and what the compiler prints is its output.

### Compile-fail tests

A compile-fail test is checked as `jaic name.jai -check` from its folder, and passes when the diagnostics equal its `//= stderr` section. Paths in them are written as placeholders, so the test passes on any machine: `$DIR` (the test's folder), `$STDLIB`, `$ROOT` (the folder with `jacket.toml`) and `$IMPORT1`, `$IMPORT2`, ... (each absolute `-import_dir`). Locations in library files are written without line and column, so updating a library does not fail the test. `// test: compile_fail("text")` needs no section and passes when the diagnostics contain the text.

### Accepting output

A compile-fail test with no expected output fails. `jacket test --create-missing` adds the section from what the compiler printed. `--accept` also rewrites the sections that differ, for golden tests too, and replaces snapshots; it adds no new section to a golden test, and leaves the stderr of a crashed program alone. Read the change before you commit it. Narrow it with a filter (`jacket test --accept --exact NAME`), since a bare `--accept` rewrites every golden output.

A new golden test needs only the opening `//= stdout` line, which `--accept` then fills.

### Snapshots

`expect_snapshot` stores `__snapshots__/NAME.snap` beside the test. A missing or different snapshot fails the test and writes `NAME.snap.new`; `--review` goes through those, and `--accept` takes them all. The [testing chapter](../book/testing.md#snapshots) has an example.

### Doc tests

The `jai` blocks in the doc comments of a library's declarations and `module.jai` are tests named `doc: Module.symbol#N`. A block with a file-level `main` is compiled as it is; otherwise its lines become a procedure body, with `Basic` and the library imported and `#import` and `#load` lines kept at file level. A failed `assert`, `expect` or `require` reports the example's line. Fence options are `no_run`, `compile_fail`, `should_fail` and `ignore`, and the notes above work without the `@` (```` ```jai,only(linux, macos) ````, `skip_on(wasm)`, `needs(...)`, `timeout(...)`). A `// test:` line in its own comment block at the top of `module.jai`, after the module's docs, applies to every example. `--doc` runs only doc tests and `--no-doc` leaves them out.

### Checking other targets

`--check-only --os <os>` type-checks every unit test, golden test and example for that system from any machine, without building or running them, which finds mistakes that only exist elsewhere:

```sh
jacket test --check-only --os windows
```

`only`, `skip_on` and module headers are matched against that system. A `compile_fail` example must still fail and a `should_fail` one must compile. Because golden tests' `#run` code still executes, mark one whose `#run` builds and runs a program `skip_on(mode = .CHECK, reason = "...")`. Use `--list --list-target` with the same compiler flags to see what a target would run.

## Running

Each unit test runs in its own process, `-j` at a time (all threads by default), `@Slow` ones first and `@Serial` ones last. With `--interp` or `--no-isolation`, tests share processes, and a crash fails one test while a new process takes the rest. Output is captured and shown with a failure (`--no-capture` streams it, `--quiet` prints only failures), and each test gets a fresh `temp_dir`, kept if it fails (`--keep-temp` keeps all). `--fail-fast` starts nothing new after the first failure. `--seed N` fixes the seed of property tests, which a failure reports.

| Status | Meaning |
| --- | --- |
| `PASS`, `FAIL`, `SKIP` | passed, failed or skipped |
| `TIMEOUT` | ran past its timeout and was killed with its process group |
| `XFAIL` | a known failure |
| `XPASS` | passed under `@Xfail`, which fails the run so that you remove the note |
| `FLAKY` | failed and then passed on a retry; counts as a pass unless `flaky-fails` |

A test that dies of a signal or a Windows exception shows the last 64 lines of its output, and native builds add a stack trace. Stopping `jacket` with Ctrl+C or a signal also stops the programs it started.

### Filtering

Words after `jacket test` select tests whose name contains them, and `--exact` takes whole names. `-E EXPR` selects with predicates, combined with `not`, `and`, `or` (or `!`, `&`, `|`) and parentheses:

| Predicate | Selects |
| --- | --- |
| `test(x)` | name contains `x`; `=x` the whole name; a glob or `/regex/` also works |
| `module(x)` | tests of a root, by module or folder name |
| `file(glob)` | tests in a file |
| `kind(k)` | `unit`, `property`, `compile_time`, `snapshot`, `golden`, `compile_fail`, `doc` or `bench` |
| `all()`, `none()` | everything, or nothing |

A `file` or `module` predicate that rules out a file also skips building it and running its setups.

### Only what changed

`--changed FILE`, repeated per file, keeps the tests a change can affect: those whose program reads the file, those of a root that gained a file nothing reads, and those that no longer compile. Compile-fail tests and doc examples follow the modules they import. If nothing selected is affected, the run says so and exits 0. jacket records what each program reads as it compiles, so this usually costs no extra compiling. The records are kept in your cache folder (`JACKET_TEST_DEPS_DIR` moves them) and expire after 30 days unused.

### Splitting a run

`--partition` splits the tests into N parts for N machines, and each computes the same split.

| Form | Part K gets |
| --- | --- |
| `hash:K/N` | tests whose name hashes to part K |
| `count:K/N` | every Nth test |
| `time:K/N` | with `--partition-times FILE` (JSON: seconds by test name), parts of about equal time; `--partition-reserve K=SECONDS` counts other work part K does |

A test missing from the times file counts as the median.

### Timeouts

Each test has its own deadline from when it starts. A test past it is killed and reported `TIMEOUT`, and under `--interp` the time to compile the program does not count. A timeout of 0 disables the limit.

### Other targets

`-os` and `-cpu` are spelled as for `jaic`. A program for another target needs `--runner` (or `--target` with a runner) to run, and compile-fail tests run without one. The runner's words are split on spaces and the program follows. With `--interp` and `-os=wasm`, tests run in the WebAssembly sandbox.

Tests, and the programs they start, get these variables:

| Variable | Meaning |
| --- | --- |
| `JAIC` | the `jaic` the run uses; a test that builds code should use it and not look on `PATH` |
| `JAIC_STDLIB` | the standard library: yours if set, else the project's own `stdlib/`, else the installed one |
| `JACKET_TEST_TARGET_ARGS` | for another target, its `-os`, `-cpu` and `-target` options, one per line, to pass to `JAIC` |
| `JACKET_TEST_RUNNER` | with `--runner`, its words, one per line, for a test that starts its own executable |
| `JACKET_TEST_DLLS` | set by you: folders whose `.dll` files are placed next to native test programs on Windows |

### Prepared inputs

A [`[[test.setup]]`](#test-setup) entry names files that tests read and a fresh checkout lacks, and the program that makes them. Before a run, jacket runs the program of each entry that the selected tests need and whose outputs are missing. If it fails, the run stops and prints the command to run by hand; `--allow-missing-prerequisites` skips the tests that need it instead.

## Coverage

`jacket test --coverage` reports which lines of the code under test ran, adding up unit tests, golden programs and doc examples. It writes lcov to `out/coverage/lcov.info` in the [output folder](output-folder.md) (`--coverage-out` changes it), or with `--coverage-format html` one page with a file tree and each source file marked with how often every line ran. Native coverage needs `llvm-dwarfdump`; `--interp` needs no LLVM. Build unoptimized.

`--coverage-by file|module` groups the table, and `--coverage-include DIR` adds folders to report. Test and bench code is not counted, and neither is code your target does not build.

To keep coverage from falling, `--coverage-record FILE` saves per-module numbers and `--coverage-baseline FILE` fails when a module or the total drops more than `--coverage-margin` points (0.5) and more than 5 lines below it. `--coverage-summary FILE` appends a Markdown table. A test process that ends without writing its coverage, such as by `_exit`, fails the run with exit status 2 and is named.

## Tests on a board

`jacket test --target Qemu_Virt_Aarch64`, or a `[target.NAME]` with a `board` ([targets](jacket.md#targets)), builds the tests for the board and runs them in an emulator, with results returned over semihosting:

```sh
jacket test --target Qemu_Virt_Aarch64 --path firmware
```

Only unit tests run. Golden tests and doc examples that run need a host and are reported skipped, while compile-fail tests and compile-only examples still run. Everything in the root has to compile for `OS == .NONE`, so keep these tests in a folder of their own. Benchmarks, snapshots and temporary folders are unavailable.

## Reports

`--format json` writes one JSON object per line as things happen:

| `type`, `event` | Fields |
| --- | --- |
| `run`, `started` | `tests` |
| `test`, `started` | `name`, `kind` |
| `test`, `slow` | `name`, `seconds` |
| `test`, `passed`, `failed`, `skipped`, `timed_out`, `xfail`, `xpass` or `flaky` | `name`, `kind`, `file`, `line`, `duration`, `attempts`, `failures` (`test`, `file`, `line`, `message`), `problems`, `created`, `subtests` (`name`, `status`, `duration`), `stdout`, `stderr`, `reason`, `temp_dir` |
| `run`, `finished` | `passed`, `failed`, `skipped`, `timed_out`, `xfail`, `xpass`, `flaky`, `not_run`, `duration` |
| `list` | `name`, `kind`, `file`, `line`, `notes` (with `--list`) |

`--junit FILE` also writes JUnit XML, and a report that cannot be written makes the run exit 2.

## Configuring tests

```toml
[test]
paths = ["libs/**"]      # roots, folders or patterns; default: the project folder
jobs = 8
timeout = 120            # seconds; 0: no limit
slow = 30                # seconds before a SLOW line
retries = 0
fail-fast = false
flaky-fails = false
runner = "node --no-warnings tools/wasi_run.ts"
needs = ["network"]

[test.profile.ci]        # --profile ci lays these over [test]
retries = 2
fail-fast = true
```

Flags win over the profile, which wins over `[test]`. `--profile NAME` also picks the [build profile](build-profiles.md) the tests are compiled with (`debug` by default, `release` with `--release`); a name that only has `[test.profile.NAME]` builds as `debug`.

### Test setup

```toml
[[test.setup]]
name = "the conformance data"              # for messages
run = "scripts/generate.py"                  # relative to jacket.toml; .py runs under python3
args = []
mentions = ["conformance/"]                # needed by tests whose code contains one of these
below = "Debug"                            # or whose file is below this standard library folder
outputs = ["conformance/expected.jai"]     # a trailing * matches any file name that starts so
root = "output"                            # or "project", for outputs beside jacket.toml
check = ["--check"]                        # arguments that make `run` fail when outputs are stale
before-build = true                        # tests read the outputs while compiling
every-run = false                          # true when the outputs describe this machine
env = { SEED = "{project}/seed" }          # {project} is the folder with jacket.toml
```

With `root = "output"`, outputs older than `run` count as missing. When they exist and the entry has `check`, `run` is started with `args` and `check`, and a failure stops the run. Entries with the same `run` and `args` run once. Setups belong to the project, not to a `[test.profile]`.
