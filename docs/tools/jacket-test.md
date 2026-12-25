# `jacket test`

`jacket test` runs the tests of a Jai project. It builds a folder's unit tests into one program, runs their cases and the golden programs side by side, and reports them as text, JSON lines or JUnit XML.

You write unit tests with the [`Testing` module](../extensions/testing.md), and golden output and compile-fail files need no module at all. The [testing chapter](../book/testing.md) walks through writing and running them, and this page is where you look things up.

Every flag is in the [command-line reference](../reference/tools.md#testing).

Exit status:

| Status | Meaning |
| --- | --- |
| 0 | every test passed, was skipped, or failed under `@xfail` |
| 1 | a test failed |
| 2 | nothing matched, the tests didn't compile, or the command line or `jacket.toml` was wrong |

`--list` shows what this machine would run. Add `--list-target` and it follows the `#if OS` and `#if CPU` of the target you pick instead, so pass it the same compiler flags as the run:

```sh
jacket test --list --list-target --interp -- -os=wasm
```


## Where tests are

A test root is a folder with a `tests/` directory or a `module.jai`.

| File | Kind |
| --- | --- |
| `tests/name.jai` that ends with expected output (`//= stdout`, `//= stderr` or `//= exit CODE`) | golden test: built and run alone, output compared |
| `tests/compile_fail/name.jai` (ending with `//= stderr`) | compile-fail test: must fail to type-check with exactly those diagnostics |
| a `.jai` file in a folder below `tests/` that ends with expected output | golden test too (`folder/name`); with `// test: compile_fail` on top, a compile-fail test |
| every other `tests/*.jai` | unit test file: all are `#load`ed into one program whose `@test` procedures are the tests |
| a ```` ```jai ```` block in a doc comment of a library (a root with `module.jai`) | doc test |

| any other `.jai` file in the root with a `@test` or `@bench` procedure | tests beside the code, see below |

Anything else below `tests/` is there for the tests to `#load` or `#import`.

### Tests beside the code

A `@test` or `@bench` procedure can sit in any `.jai` file of the project, right next to the code it tests. It's the note that counts, not the folder: every `.jai` file under the root with the note in its code (not in a comment or a string) is a test file.

- A file inside a library (the nearest folder above it with a `module.jai`) runs in that module: the test program imports the library by name, so the tests see what the library's own files see. The procedure must not be under `#scope_file`.
- Any other file is `#load`ed into the unit program like the files of `tests/`, and has to `#import` what it uses.
- Tests are never compiled into the program `jacket build` writes.

The search leaves out hidden folders, the files git ignores, the paths `[format] ignore` and `[lint] exclude` name, folders with their own `jacket.toml`, and the `tests/` and `benches/` folders of the root, which have their own rules. Filters, `--path`, `--check-only`, `--list` and `--partition` apply to these tests as to the others. Files without a `@test` or `@bench` text are not read further.

All the unit test files make up one program, so two of them can't `#load` the same helper file (you'd get `module-already-loaded`). Put shared helpers in a folder with a `module.jai` and `#import,dir` it from each.

Unit tests run in their root's folder, so a relative path reads a file from there, with `--interp` too.

### Two layouts

- **A library** (`Name/module.jai`, `Name/tests/`): the parent folder is an import folder, so tests `#import "Name"`. A library inside the standard library gets no extra import folder. `stdlib/Extensions/Name` tests write `#import "Extensions/Name"`, and `#import "Name"` finds `stdlib/Name`. Only a library root has doc tests.
- **A project** (`tests/` beside the code, no `module.jai` in the root): `[project] import-path` folders and the root's `modules` folder are passed as `-import_dir`. With `import-path = ["src"]` and `src/Name/module.jai`, tests can `#import "Name"`.

### Choosing roots

A test root is picked by the first of these that applies:

1. The `--path DIR` folders.
2. The folders `[test] paths` in `jacket.toml` names. When the current directory is inside some of them, only those count. Of nested roots, the innermost counts.
3. The nearest folder, from the current directory up to (not including) the project folder, that has a `tests/` folder or a `module.jai`.
4. The project folder.

So `jacket test` in `examples/kvdb` tests `kvdb` when only `examples/` has a `jacket.toml`.

With several roots, test names get the root's folder as a prefix (`Bit_Array::finds_the_first_set`). `--list` prints the roots that have tests. `--roots` prints every root and runs nothing, for scripts.

An entry of `[test] paths` is a folder or a [path pattern](jailint.md#path-patterns). `stdlib/**` is every folder below `stdlib`. An entry that leads out of the project, such as `../other`, is an error.

- A pattern selects each folder it matches that has a `tests/` folder or a `module.jai`. Nested ones (`stdlib/Android` and `stdlib/Android/Toolchain`) are both roots.
- The search skips hidden folders, `tests/` folders, and anything `[format] ignore` or `[lint] exclude` match.
- A root with nothing to run is silent, so a new module needs no entry.
- A plain folder is taken as written.

Doc examples of `stdlib/internal/*` modules are not run from there, because a program cannot import them. The public module that reaches them runs them, through `#load` or through `#import` of an `internal/...` module at any depth. A file two public modules reach runs under the first root in path order.

## Writing tests

The [testing chapter](../book/testing.md) has examples of tests, checks, `@cases` and `@property`. Here are all the options.

On a unit test they're notes after the body. A golden or compile-fail file takes them from `// test:` lines at the top of the file, and so does a unit file that wants one for every test in it:

```jai
// test: only(.LINUX,.MACOS) timeout(10)
```

| Note | Effect |
| --- | --- |
| `@timeout(N)` | kill after N seconds (0: no limit); default `--timeout`, else `[test] timeout`, else 120 |
| `@slow` | known slow: started first, no `SLOW` line |
| `@serial` | runs while no other test in this run does |
| `@cases(LIST)` | once per entry, each a subtest ([Testing](../extensions/testing.md#checks-cases-snapshots-and-the-test-program)) |
| `@property`, `@property(N)` | once per generated input (100 by default); `@generate(NAME)` supplies values |
| `@compile_time` | run inside the compiler, once per build, and replayed by the program |
| `@retries(N)` | retries for this test |
| `@only(...)` | run only on these targets: `.LINUX`, `.MACOS`, `.WINDOWS`, `.WASM`, `.ANDROID`, `.X64`, `.ARM64`, `.INTERP`, `.NATIVE`, `.CHECK`; every kind named must match |
| `@skip_on(...)` | skip on any of these; `reason = "text"` explains |
| `@needs(.NETWORK)` | skip unless the run has the capability (`--needs network`, `JACKET_NEEDS=network`, `[test] needs`) |
| `optional(NAME)` | skip, instead of failing, when an `args(...)` entry uses `${NAME}` and the variable is unset (`optional(JAIC_TEST_FONT_PATH)`) |
| `@interp_only`, `@native_only` | run only with / without `--interp`; a `--check-only` run counts as without |
| `@exit(N)` | the program must exit with status N, with no failed check |
| `@should_fail`, `@should_fail(word)`, `@should_fail("a", "b")` | must fail; with text, the failure message or stderr must contain it (any one of several when the note starts with a quote) |
| `@xfail`, `@xfail(reason)` | known failure, reported `XFAIL`; passing is an error |
| `@allow_leaks` | the tracking allocator reports no leaks |
| `@args("a", "b $TEMP/x")` | golden: program arguments. `$TEMP` is a fresh folder, `$DIR` the test file's folder, `${NAME}` an environment variable (must be set, so a missing input is never a silent pass) |
| `@warns("text")` | golden: the compiler must warn with this text |
| `@check_only` | golden: only type-check, so another target needs no runner for it |
| `@compile_fail` | file header only: the file is a compile-fail test |

`--needs` and the `JACKET_NEEDS` variable, a comma-separated list, name the capabilities the machine has; a run has both together, and `[test] needs` applies when neither is given. Every program the run starts gets the list in `JACKET_NEEDS`, so a program can ask `needs_declared("gpu")` (`Extensions/System`) and fail, not skip, when a device the run promised is missing.

`mode = .NATIVE` (`.INTERP`, or `.CHECK` for a `--check-only` run), `cpu = .ARM64` (or `.X64`) and `host = .X64` (or `.ARM64`) narrow a call: `skip_on(.WINDOWS, cpu = .ARM64)`, `only(.WASM, mode = .INTERP)`. `host` is the CPU `jaic` itself runs on, for a test whose `#run` code executes that CPU's own instructions: `only(.X64, host = .X64)`. Without names they mean any OS.

- A header may hold several calls. Every `only(...)` must pass.
- Under `-os wasm` the CPU is `wasm`, so `only(.X64)` never runs a test as wasm.
- An unknown note is a warning and is ignored.
- Spaces inside a note's parentheses work: `@skip_on(.MACOS, reason = "needs a display")` is one note. A `// test:` line takes them too.

### Golden and compile-fail tests

The expected output is the last thing in the test file, a block of comment lines:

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
| `//= stdout`, `//= stderr` | opens the expected standard output or error; the `//|` lines after it are the output's lines |
| `//= exit CODE` | the exit status the program ends with |
| `//\ no newline` | after the last `//|` line: the output does not end with a newline |

A golden test passes when its exit status equals the `//= exit` code (default 0), and its stdout and stderr equal the `//= stdout` and `//= stderr` sections that exist. A stream with no section is not checked, and a section with no `//|` lines expects empty output. Line endings are compared as `\n`.

- A line is written after `//| `, and an empty line is a bare `//|`.
- A backslash is written `\\`, a control character other than a tab `\xNN` (`\x1b`), and spaces and tabs at the end of a line `\x20` and `\x09`, so editors that trim lines change nothing.
- Naming a stream twice adds another accepted output, for machine-dependent results (a sound device that is or is not present).
- A block that does not read (an unknown `//=` line, a bad escape) fails the test with the line number.

A program that must fault at run time is a golden test with `// test: should_fail("text")` on top and a (usually empty) `//= stdout` section. A golden program with no `main` is only type-checked, and what the compiler prints is its output.

A compile-fail test is checked with `jaic name.jai -check -quiet -no_color` from its folder. It passes when the diagnostics equal its `//= stderr` section, with these paths written as placeholders:

| Placeholder | Path |
| --- | --- |
| `$DIR` | the test's folder |
| `$STDLIB` | the standard library (absolute, or `<stdlib>` as `jaic` prints it) |
| `$ROOT` | the project folder (the one with `jacket.toml`) |
| `$IMPORT1`, `$IMPORT2`, ... | each absolute `-import_dir` folder, in flag order |

Only whole paths are replaced (`/r` does not match inside `/rs`). The first of `$STDLIB`, `$DIR`, `$ROOT`, `$IMPORTn` that fits wins, and separators after a placeholder become `/`. A path outside all of them, such as a system library, stays as printed, so a test should not depend on one.

A location in a library source (a `.jai` file under `$STDLIB` or `$IMPORTn`) is written without its line and column, so updating the library does not fail the test: `$STDLIB/Basic/scalar.jai: note: ...`.

`// test: compile_fail("text")` needs no `//= stderr` section and passes when the diagnostics contain the text.

A compile-fail test with no `//= stderr` section fails. `jacket test --create-missing` adds the section from what the compiler printed and says `created <file>`. Read it over, then commit it. `--accept` writes it too, and rewrites the ones that differ. A `.jai` file below `tests/` with no expected output at all is not a test.

`--accept` writes the output into the block at the end of the test file instead of comparing. It rewrites the `//= stdout`, `//= stderr` and `//= exit` sections that exist and adds none; the `//= stderr` of a program that crashed stays as it is. For compile-fail it writes the `//= stderr` section. Of several accepted outputs it keeps those that match and rewrites the first. It also replaces snapshots. Narrow it with filters: `jacket test --accept --exact NAME`. A bare `--accept` rewrites every golden output.

### Snapshots

`expect_snapshot` stores `__snapshots__/NAME.snap` beside the test file. A differing or missing snapshot fails the test and writes `NAME.snap.new`. `--accept` replaces snapshots in place, and `--review` goes through the `.snap.new` files. Usage is in the [book chapter](../book/testing.md#snapshots).

### Doc tests

Examples in a library's doc comments are tests. The comment is the `//` run or block comment directly above a constant declaration, or the run that opens `module.jai`.

jacket gets the comments from `jaic -doc_comments DIR`, passing the `-import_dir` folders the tests compile with, so an alias of a module in one of them takes that module's docs. If `jaic` can't be started or can't read a library, the run fails instead of testing no examples. An alias without its own comment forwards to its target, so an example runs once.

- Each block is a program importing `Basic` and the library. A block with a file-level `main` is used as is. Otherwise its lines become a procedure body, with `#import` and `#load` lines moved to file level.
- A failed `assert`, `expect` or `require` fails the test and shows the example's line and code. The Testing module prints each as `FILE:LINE: MESSAGE` (later lines indented four spaces), and jacket reads them from the example's standard error. A failed `assert` ends its test with that report instead of the stack trace, and the tests after it run in a new program.
- Only fences starting with `jai` are tests. The fence options (`no_run`, `compile_fail`, `should_fail`, `ignore`) are in the [book chapter](../book/testing.md#doc-tests). The notes above also work as options without the `@`: ```` ```jai,only(linux, macos) ````, `skip_on(wasm)`, `needs(...)`, `timeout(...)`.
- A `// test:` line in its own comment run at the top of `module.jai` (after the module docs, with a blank line on each side) applies to every doc test of the library. A module with no wasm target writes `// test: skip_on(.WASM, reason = "needs threads")` once. It is a header like a test file's and is not part of the module docs.
- Doc tests are named `doc: Module.symbol#N`. `--doc` runs only doc tests, and `--no-doc` leaves them out.

### Checking examples for another OS

`--check-only --os <os>` type-checks every unit test, golden test and example for that target from any machine. It does not build, link or run anything. `--cpu` picks the CPU. A module that asserts its OS has its unit tests found and checked for the target, so `--os macos` on Linux checks the tests of a macOS-only module. Unit tests of another target are found by type-checking them, so a `@cases` test is one test there, without its cases.

```sh
jacket test --check-only --os windows
```

This is how you catch mistakes that only exist on another OS, such as a struct member Windows names differently, without owning one.

- `only(...)` and `skip_on(...)` notes on a fence, and the `// test:` header of `module.jai`, are matched against `--os`, not the host.
- Every example is checked as `no_run` is: a `compile_fail` example must still not compile and a `should_fail` example must compile. Mark a limit of the target with a note (in the module header when the whole module lacks the target). Otherwise fix the example.
- A unit test root is checked as a whole with every procedure kept (`-no_dce`). `--doc` limits the check to examples.
- With `--partition`, each unit test file is checked by the part that keeps its first test, so the parts split the checking instead of each repeating it. Roots are checked `-j` (at most 4) at a time.
- A golden test's `#run` code still runs, so a check that fails is held to its `should_fail` or `xfail`. A test whose `#run` builds and runs a program says `skip_on(mode = .CHECK, reason = "...")`, since `-check` writes no output for the workspaces a metaprogram creates.

CI runs it for the four OSes in the stdlib type-check job ([testing](../maintainers/tools/testing.md)).

## Running

The [book chapter](../book/testing.md#running-tests) shows the flags you'll use day to day, and the [command-line reference](../reference/tools.md#testing) has all of them. What happens during a run:

- Each unit test runs as `tests --run NAME` in its own process, `-j` at a time (default: the machine's threads). `@slow` tests start first, and `@serial` ones run last, alone.
- With `--interp` or `--no-isolation`, tests are batched `-j` ways per process, because every `-interp` process compiles again. A crash fails that test, and a new process picks up at the next one.
- A test's output is captured and shown with its failure. `--no-capture` streams it, one test at a time. `--quiet` prints only failures and the summary.
- Each test gets a fresh `temp_dir`. A failing test's is kept and printed. `--keep-temp` keeps all of them.
- `--fail-fast` starts no new tests after the first failure.
- `-os` and `-cpu` are spelled as in jaic. A cross-built test needs `--runner` to run it (compile-fail tests still run): without one the run fails and says how many tests it could not run. `--runner` is split on spaces, and the program and its arguments follow. `--target TRIPLE` for another machine, with no runner, fails before building and names the fix.

Statuses:

| Status | Meaning |
| --- | --- |
| `PASS`, `FAIL`, `SKIP` | the test passed, failed or was skipped |
| `TIMEOUT` | the test ran past its timeout |
| `XFAIL` | known failure |
| `XPASS` | passed under `@xfail`; fails the run so the note gets removed |
| `FLAKY` | failed, then passed on a `--retries` attempt; a pass unless `flaky-fails` |

### Timeouts and crashes

A test past its timeout has its process group killed and is `TIMEOUT`. A timeout of 0 disables the limit.

- Plain golden programs use their declared timeout from process launch, even without Testing records.
- Framed unit programs keep a separate deadline for each test, from when it starts. Under `--interp`, the time the module takes to compile first is not counted.
- Closing both output streams does not end supervision. Jacket waits for the process and checks its completion before declaring an expired deadline.

A test whose process dies of a signal (or a Windows exception such as `0xC0000005`) shows the last 64 lines of its stdout and stderr under the failure, for unit tests and golden tests alike. Native test builds pass `-backtrace_on_crash`, so stderr also has `crash signal N at 0xADDR` and a `native stack:` trace. `-no_backtrace_on_crash` after `--` turns the trace off. `--interp` runs have none.

### Running only what changed

`--changed FILE` keeps the tests a change to FILE can affect. Repeat it per file. It applies before `--partition` splits what is left. Pass paths as they exist from the current directory. When the change affects none of the selected tests, the run says so and exits 0.

- A unit-test root, a golden program and a compile-fail test are kept when their program reads FILE (the `--list --deps` closure).
- A compile-fail test and a root's doc examples cannot be compiled alone, so they stand for the modules they `#import`.
- A test whose program does not compile is kept, since a deleted file breaks its importers. So is every test of a root that gains a file no program reads (a new test, a data file).
- `Basic` changes keep nearly everything.

What a program reads comes from the [dependency store](#dependency-store), so a warm store costs no compiles.

### Partitions

`--partition` splits the tests into N parts so several machines can each run one.

| Form | Part K gets |
| --- | --- |
| `hash:K/N` | tests whose name hashes to part K of N (stable across machines) |
| `count:K/N` | every Nth test |
| `time:K/N` | with `--partition-times FILE` (a JSON object of seconds per test name), tests dealt slowest first to the part with the least time so far, so the parts take about equal time. `--partition-reserve K=SECONDS` (repeatable) counts the other work part K does, such as a CI job's extra steps, as load before the first test is dealt |

A test missing from the times file weighs the median of those listed. The split depends only on the set of names and the times, so each part computes it on its own. CI keeps the table in its cache, not in git: `tools/ci/test_times.py` builds it from `--junit` files of a complete run on main, and each run restores the newest into `tools/ci/test-times.json`. With no saved table every test weighs the same.

### Filter expressions

`-E` or `--filter-expr EXPR` selects tests with predicates. It combines with positional filters.

| Predicate | Selects |
| --- | --- |
| `test(x)` | name contains `x`; `=x` whole name; a glob (`*`, `?`, `[..]`, `{a,b}`) for the whole name; `/re/` a regular expression |
| `module(x)` | tests of a root, by the module name or folder name |
| `file(glob)` | tests in a file |
| `kind(k)` | `unit`, `property`, `compile_time`, `snapshot`, `golden`, `compile_fail`, `doc`, `bench` |
| `all()`, `none()` | every / no test |

Operators, tightest first: `not` / `!`, `and` / `&`, `or` / `|`. Parentheses group.

A `file` or `module` predicate that rules out a test file also keeps it unbuilt, and its [setups](#test-setup) unrun. `test` and `kind` are only known once the file is built, so they narrow nothing before that.

`--seed N` sets the property-test seed. Otherwise one number is drawn per run, and each test mixes in its name.

### Which compiler

Tests and the programs they start get `JAIC`, the path of the `jaic` that `jacket test` is running with. A test that builds code with `jaic` reads it, and fails when it is not set: it does not look for `jaic` on the path.

When the run builds for another target (`-os`, `-cpu` or `-target` after `--`), tests also get `JACKET_TEST_TARGET_ARGS`: those options, one per line, name then value. A test that builds a library or program to load or start from the test passes them to `jaic`, so it is built for the target the test runs on.

With `--runner`, tests get `JACKET_TEST_RUNNER`: the runner's words, one per line. A test that starts its own executable puts them before it, because the host cannot start a program of another target. It is not set for a runner whose words hold `{exe}` or `{args}`.

### Which standard library

Every `jaic` that `jacket test` starts gets `JAIC_STDLIB`. The first of these decides:

1. `JAIC_STDLIB` in the environment.
2. The project's own `stdlib/`, if it holds the library (so a git worktree tests its own checkout).
3. What `jaic -print_stdlib` reports.

`$STDLIB` in expectations is its canonical path, and `$ROOT` is the project folder.

Native libraries are searched in `<stdlib>/../target/native-libs/<os>-<cpu>`, then in the main checkout's, where `build_native_libs.py` puts them.

### Prepared inputs

A project can name files that its tests read and that a fresh checkout lacks, and the program that makes them: a `[[test.setup]]` table in `jacket.toml` ([below](#test-setup)). Before the run, `jacket test` finds the setups that the selected tests need and whose outputs are missing, and runs each program once. This repository's own `jacket.toml` has one for each set of published test vectors, so a download that is refused stops only the modules that read it, and others for the fixture data, the llhttp and Image cases, the expected values of the Pack, Linear, Geometry, Noise, Spatial, Tls host name, SIMD and Basic word boundary tests, the program of the Math numeric test, and the Debug helper.

A test needs a setup when its code (comments ignored) contains one of the setup's `mentions`, or its file is below the setup's `below` folder. Inputs are looked for in `JACKET_OUTPUT_DIR` when set, else in `target/`. The Gltf sample models are not part of `data`. Fetch them with `tools/conformance/gltf/fetch.py --samples`.

A source file that cannot be read stops the run with its path and the reason: guessing that it needs nothing would only fail later, less clearly.

If `python3` is missing or a program fails, the run stops with the command to run by hand. A failure list ending in `missing build outputs` names the rest with the command that builds each. `tools/native_libs/ci_native_deps.sh full` builds them all the way CI does.

On macOS and Linux the run also builds the small C probe libraries some stdlib test drivers link, with `cc` and `ar`. These are `thread_sdk_identity`, and on macOS `unmapping_protection` and `window_gl_probe`. They go into `jacket-test-probes/` of the output directory. A probe that does not build stops the run with the failing command. `--allow-missing-prerequisites` turns a missing probe or prepared input into a skip, each with the command that builds it. It does the same for a [setup](#test-setup) whose program fails, such as a download that is refused: the tests that need it are skipped with the reason. Without the flag, the run stops and names the command to run by hand.

### Coverage

`jacket test --coverage` reports which lines of the code under test ran.

- It writes lcov (`--coverage-out FILE`, default `out/coverage/lcov.info` in the [output folder](output-folder.md)). With `--coverage-format html` it writes one self-contained page: a file tree with each folder's and file's share of lines run, the files that miss the most, and each file's source coloured as Jai with how often each line ran. `n` and `p` jump between missed blocks; when the runs tell tests apart, clicking a count lists the tests that ran the line.
- `--coverage-by file|module` groups the table.
- `--coverage-include DIR` adds folders to report (`stdlib` for the whole standard library).
- Files under `tests` or `benches` are not reported, and neither are the lines of a `@test` or `@bench` procedure written beside the code.

Every program the run executes is built with `jaic -coverage` (coverage), and lines add up across unit tests, golden programs and doc examples. Native coverage needs `llvm-dwarfdump` (`LLVM_PREFIX`, Homebrew LLVM or `PATH`). With `--interp`, every program runs as `jaic -interp -coverage` and needs no LLVM. Build unoptimized, since `-O2` moves blocks. Procedures nothing references are added as never run, except those the target cannot build: code in a branch of `#if OS` or `#if CPU` the target drops, and files that are only `#load`ed or `#import`ed there (a `windows.jai` loaded under `#if OS == .WINDOWS`, a module `Desktop` imports only on macOS) do not count on Linux. The run also records which tests ran each line (coverage).

A test process writes its coverage as it exits on its own. One that ends without it (`_exit`, a handler that never returns), or whose file is cut short, makes the run fail with exit code 2 after the report is written. The failure names the processes, and no baseline is compared or recorded. Look at how that program exits before suspecting the report.

**Baselines** keep coverage from dropping:

- `--coverage-record FILE` writes per-module numbers as JSON.
- `--coverage-baseline FILE` exits 1 when a module or the total falls more than `--coverage-margin` points (default 0.5) below the baseline and runs more than 5 lines fewer than the baseline's share would.
- `--coverage-summary FILE` appends a markdown table.

CI runs `tools/ci/stdlib_coverage.sh` against `tools/ci/coverage-baseline.json` with `--seed 1`. Re-record with `tools/ci/stdlib_coverage.sh --record`. The `coverage-baseline` artifact holds the measured JSON and `stdlib-coverage.lcov`. Diff the lcov of two runs to see which lines moved.

On Linux and other non-Apple targets, the DWARF 5 line table keeps every file's lines only because the compile unit's file has a name of its own ([debug info](../targets/debug-info.md)). If a module's whole `module.jai` reads 0%, inspect `llvm-dwarfdump --debug-line` for its folder.

### Watching

`--watch` polls the test roots and import folders for `.jai` changes and reruns after 200 ms of quiet. If every changed file is a test file, only those tests run.

## Tests on a board

`jacket test --target Qemu_Virt_Aarch64` (or a `[target.NAME]` with a `board`, [targets](jacket.md#targets)) builds the tests for the board and runs each group in an emulator.

```sh
jacket test --target Qemu_Virt_Aarch64 --path stdlib/Extensions/Embedded
```

The result comes back as records on the board's semihosting console, whose standard output and standard error stay apart. The arguments go in through the semihosting command line (`-append {args}`).

- Only unit tests run. Golden tests and doc examples that run build host programs, so they are reported as skipped.
- Compile-fail tests and doc examples that only compile need no runner and run, checked for the host without the board's plugin.
- Everything in the root has to compile for `OS == .NONE`. Put such tests in a folder of their own and select it with `--path`.
- Benchmarks need a clock and do not run.
- Snapshots and temporary folders need files and are unavailable.
- `--args-from-stdin` does not apply.

## Output formats

`--format json` writes one JSON object per line as things happen:

| `type`, `event` | Fields |
| --- | --- |
| `run`, `started` | `tests` |
| `test`, `started` | `name`, `kind` |
| `test`, `slow` | `name`, `seconds` |
| `test`, `passed` / `failed` / `skipped` / `timed_out` / `xfail` / `xpass` / `flaky` | `name`, `kind`, `file`, `line`, `duration`, `attempts`, `failures` (`test`, `file`, `line`, `message`), `problems`, `created`, `subtests` (`name`, `status`, `duration`), `stdout`, `stderr`, `reason`, `temp_dir` |
| `run`, `finished` | `passed`, `failed`, `skipped`, `timed_out`, `xfail`, `xpass`, `flaky`, `not_run`, `duration` |
| `list` | `name`, `kind`, `file`, `line`, `notes` (with `--list`) |

`kind` is `test`, `golden`, `compile_fail`, `doc` or `bench` (`subtest` for `@cases` cases in `list`).

`--junit FILE` also writes JUnit XML. A run whose report cannot be written exits with 2.

The VS Code extension and `jailsp` are built on this JSON ([VS Code extension](../editors/vscode-extension.md)). Other tools read the fields too, so add fields freely, and change or remove one only with a changelog line.

## Configuring tests

```toml
[test]
paths = ["stdlib/**"]    # test roots, folders or patterns; default: the project folder
jobs = 8                 # -j
timeout = 120            # seconds; 0: no limit
slow = 30                # seconds before a SLOW line
retries = 0
fail-fast = false
flaky-fails = false      # FLAKY fails the run
runner = "node --no-warnings tools/wasi_run.ts"
needs = ["network"]

[test.profile.ci]        # --profile ci: these over [test]
retries = 2
fail-fast = true
```

Flags win over the profile, and the profile wins over `[test]`.

### Test setup

```toml
[[test.setup]]
name = "the Pack conformance data"        # for messages
run = "tools/conformance/pack/generate.py"  # relative to jacket.toml; .py runs under python3
args = []
mentions = ["pack-conformance/"]          # a test needs this when its code contains one of these
below = "Debug"                           # or when its file is below this stdlib folder
outputs = ["pack-conformance/expected.jai"]  # `*` at the end: any file name with that start
root = "output"                           # or "project": outputs are below the folder with jacket.toml
check = ["--check"]                       # arguments that make `run` exit nonzero when outputs are stale
before-build = true                       # tests read the outputs while they compile
every-run = false                         # true: the outputs describe this machine
env = { PACK_SEED = "{project}/seed" }    # {project} is the folder with jacket.toml
```

Setups are for the project, so they are not part of a `[test.profile.*]`. With `root = "output"`, an output older than `run` counts as missing, so a script that changed runs again. When the outputs exist and the entry has `check`, `run` is started with `args` and `check`; a nonzero exit stops the run with what it printed and the command that builds the outputs. Entries that use the same `run` and `args` run once. With `every-run = true` the program runs before every run that needs the entry, for outputs that depend on the machine, such as its processor's features.

`--profile NAME` also picks the [build profile](build-profiles.md) the tests are compiled with: `debug` by default, `release` with `--release`. A name that has only a `[test.profile.NAME]` builds as `debug`.

Environment variables:

| Variable | Use |
| --- | --- |
| `JAIC` | set for tests: the `jaic` `jacket test` runs with |
| `JACKET_TEST_RUNNER` | set for tests run with `--runner`: its words, one per line |
| `JACKET_TEST_TARGET_ARGS` | set for tests of another target: its `-os`, `-cpu` and `-target` options, one per line |
| `JAIC_STDLIB` | the standard library to use |
| `TMPDIR` | the work folder |
| `JACKET_TEST_DEPS_DIR` | the [dependency store](#dependency-store) |
| `JACKET_TEST_DLLS` | a path list of folders whose `.dll` files are hard-linked next to every native test program (how a Windows test finds `SDL3.dll`, or a replacement `opengl32.dll`) |

## Target selection

Target filters, cross-target skips and runner routing use the final compiler arguments. `jacket test --os windows -- -os=wasm` selects wasm tests and needs a wasm runner.

- Repeated OS or CPU flags keep the last value. `-target` overrides both whatever the order.
- CPU aliases and defaults come from the compiler's shared `Selection` policy. Cross-OS checking defaults to x64, and wasm builds have the wasm CPU in every mode.
- Host-side discovery removes target options, including inline values and triples, using the option table of `jaic-cli-args`. Values of unrelated flags, plugin options and arguments after `-` or `--` keep their meaning. Target-side builds keep the user's argument bytes.
- A metaprogram that changes its workspace target is outside this selection, because its target can't be known before it runs.
- Forwarded compiler mode switches are resolved once, then removed before the per-case commands are built. Compile-fail cases keep `-check` during an interpreted run, and host discovery keeps its own interpreter mode. Conflicts such as `-check -interp` stay errors, including with `--check-only`. A forwarded `-interp` selects interpreted execution too. Use `jacket test --list --deps` for dependency lists. Forwarding `-deps` is rejected.
- Compile-only cases use checking target rules, and native link support is validated when a program is built. Compile-fail and check-only examples can therefore select cross-target filters without a foreign linker.

## Requirements

`jaic` and the `Extensions/Testing` module. `serde_json` is used for JSON output and `regex-lite` for `/regex/` filters. `--coverage` needs `llvm-dwarfdump` and `jaic -coverage`. `--runner` programs such as `node` are the user's.

## How a test run works

Per root, `jacket` writes `tests.jai` (one `#load` per unit test file) into a work folder under the temp directory and compiles it:

```
jaic tests.jai -quiet [-os/-cpu/flags] [-import_dir ROOT_PARENT] -exe tests +Extensions/Testing/Discovery
```

The Discovery plugin finds the `@test` and `@bench` procedures, adds the test table and entry point, and prints a `manifest` record per test on standard output. One compile finds the tests and builds them. Roots build in parallel (at most four). A root that doesn't compile stops the run before any test starts.

- **`--interp`** has no program to write. The first `jaic -interp` process runs with the plugin and starts the first tests. jacket then writes `program.jai` (which compiles only what tests reach) for the other processes.
- **`--interp` roots beyond `-j`**: only the first `-j` roots keep their compiling process waiting (`warm` in `build::unit`), because each waiting process is a whole compiler in memory. The others compile again when they run, as `program.jai` processes do.
- **`--interp -os wasm`**: the sandbox prints only when the program ends, so the first process runs `-- --list` and every run is a `program.jai` process.
- **`--list`** builds and runs nothing. `--list --deps` prints the source files the compiles read.
- **Dependency lists:** every compile above, and each golden program's build or `--interp` run, also passes `-deps_file` (see [Dependency store](#dependency-store)).

Doc examples and golden programs of a root build as shared programs too (`shared.rs`, `batches.rs`). A group of up to 24 cases is one generated program that imports each case's file as a module and runs the case it is told: an example by its number as an argument, a golden program through the `JACKET_SHARED_CASE` environment variable, so its own arguments stay its own, from a link named like its stand-alone program. Each case still runs in its own process with its own timeout, output and exit status. A group builds the first time a worker needs it.

- A case the compiler rejects is dropped from the group, and the group builds again without it. The dropped case then builds alone and reports its own errors. Diagnostics that name no case split the group in halves.
- A golden program builds alone when it has `args` or `warns`, has no `main`, imports `Compiler`, uses `#add_context` or reads `command_line`. `compile_fail` tests always build alone.
- `no_run` examples, golden programs marked `check_only`, and every case under `--check-only`, are type-checked together with `-check -no_dce`.
- `--interp`, coverage runs, a runner and `-os wasm` runs build each case alone, since a program told its case by the environment or by an argument needs a native process. Under `-os wasm --check-only` the cases are still type-checked together.

The test program (`stdlib/Extensions/Testing/runner.jai`) takes these flags:

- `--list`
- `--run NAME... [--temp DIR]`
- `--seed N`
- `--accept`
- `--args-from-stdin`: block until standard input ends, then read the arguments from it. This is how `--interp` hands its first tests to the process that compiled them.

With `--run` it writes records to standard error: `\x02`, the kind, fields separated by `\x1f`, then `\x03`. Kinds:

| Kind | Fields |
| --- | --- |
| `start` | |
| `fail` | name, file, line, message |
| `skip` | |
| `end` | `pass`, `fail` or `skip` |
| `missing` | |
| `case` | with `--list`, on standard output |

Everything else on either stream is the test's own output. A process that stops after `start` without `end` crashed in that test (`exec.rs` turns its status into the reason).

### Dependency store

`--changed` needs the source files each test program reads. The compiles jacket does anyway pass `jaic -deps_file <entry>`: a root's unit-test build or listing, and a golden program's build, check or `--interp` run. The store is the folder of those entries: `jacket/test-deps` in the user cache folder, or `JACKET_TEST_DEPS_DIR` (CI points it at a cached folder).

`jacket test` stops with an error when there is neither a cache folder nor the variable, or when it cannot read or write the store. A compiler that does not start while `--changed` lists a program's reads is an error, not a reason to keep every test.

An entry is named by a hash of:

- the `jaic` binary's build id (the GNU build id on Linux, the UUID on macOS), read from the start of the file; a binary without one, such as a Windows executable, is named by its size and modification time;
- the standard library path;
- the program (its path, or its text for a generated program such as a root's `tests.jai`);
- the compiler flags and the root's flags;
- whether the Discovery plugin runs.

The mode (build, `-interp`, `-check`) and the `-add` that points at the prepared probe libraries are not part of the name.

`--changed` reads the store first. A program with no entry is compiled with `jaic -check -deps_file`, `-j` programs at a time. This covers compile-fail tests and doc examples through a stand-in program of their imports. A compile that fails leaves no entry, and a program with no list is always kept.

A stored list can be older than the files, which is sound for selection. A program starts reading a new file only if a file it already read changed to import or load it, and that file is in the old list. A new file that shadows module resolution is the unlisted file of a root, which `--changed` selects. This holds within one checkout, so cache one store per checkout history, not across unrelated branches.

Entries (dependency lists and listings) not used for 30 days are deleted when the store is opened. Remove the folder to start over.

### Listing cache

Listing a root compiles it in the interpreter, or only type-checks it for a `--check-only` run of another target. The result does not depend on the part of a split. `--list` and `--check-only` keep what the Discovery plugin found in the store, as a `.listing` file named like the root's dependency entry. A second `--check-only --os <os>` (or another `--partition`) over unchanged sources then finds the tests without compiling.

The entry holds the tests and cases and a SHA-256 of every source file the compile read. It is used only while the dependency entry exists and every one of those files hashes the same.

- A changed compiler, standard library path, flag or test file list names another entry.
- A file modified within two seconds of the compile's start is not trusted, and no entry is written.
- A run that measures coverage always compiles.
- A change that adds a file the compile never read (a module that now shadows an earlier import folder) can leave a wrong listing. Remove the store's `.listing` files to clear it.

## Stopping a run

`jacket` calls `jaic_toolchain::stop_with_parent::install` first thing in `main`, so every command takes the programs it started with it, not only `jacket test`. On Unix `jacket` leads a process group of its own unless it is the terminal's foreground job, so what it starts inherits the group. `SIGINT`, `SIGTERM` and `SIGHUP` kill every process group `exec::spawn_command` recorded with `track`, send `SIGTERM` to the group `jacket` leads (`SIGKILL` after two seconds), then exit with `128 + signal`. On Windows `jacket` joins a job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so the programs end however `jacket` does, including from Task Manager; Ctrl+C, Ctrl+Break and a closing console end `jacket`. The tests are `crates/jaic-toolchain/tests/stop_with_parent.rs` (Windows) and `crates/jacket/tests/stopped_run_children.rs` (Unix).
