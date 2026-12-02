# Coverage

`jaic -coverage` builds a native program that records which basic blocks ran. `tools/coverage/report.py` maps them back to source lines and functions and prints per-module and per-file coverage for `stdlib/`. It can also write an lcov file for editor gutters. Coverage of the Rust crates is separate: [Rust code coverage](rust-coverage.md).

```sh
tools/differential/jaic_sweep.py --coverage target/cov modules
tools/coverage/report.py report target/cov --lcov target/cov.info --least 10
```

`report.py report DIR` merges every JSON in `DIR` (a block counts as hit if any run hit it) and prints a table from least to most covered. A module is a top-level `stdlib/` entry. `internal/<x>` and `Extensions/<x>` count separately.

## Options

- `jaic -coverage` works with `-sanitize` and with `-interp`.
- `JAIC_COVERAGE_DIR` and `JAIC_COVERAGE_FILE` set where counts are written.
- `report.py report` takes `--root`, `--files`, `--least N`, `--lcov FILE` and `--json`.
- `LLVM_PREFIX` (or the `llvm-sys` variable) selects the LLVM whose `llvm-dwarfdump` and `llvm-symbolizer` are used ([LLVM setup](llvm-setup.md)).

## Interpreted programs

`jaic -interp -coverage` records lines without LLVM, on any `-os` and `-cpu`. It writes lines instead of blocks:

```
jaic-coverage 2
interp
file /abs/path/a.jai
12 3
13 0
```

Only procedures that were entered are listed. `jacket test --coverage` adds the rest from source ([jacket test](jacket-test.md)). Compile-time code in the same process (`#run`, plugins) is counted too.

## Which test ran a line

`jacket test --coverage` also records which tests ran each line. The test runner (`Extensions/Testing`) calls `jaic_coverage_mark(name, count)` where a test or subtest (`test/sub`) starts, and again with the test's name when a subtest ends, but only in a program built with `-coverage` (`_JAIC_COVERAGE` is true there). After the totals, the run file lists what ran in each test:

```
test parses_numbers
0-14 20 31-32
```

A native program lists runs of rows of its block table (counting from 0). An interpreted program lists runs of lines under a `file` line, as above. Code that ran before the first test belongs to none. A golden program or doc example is one test per process, so everything it ran is attributed to it.

A native process finds a test's blocks by comparing the counts at each mark, so nothing is added to a block. A block whose count had already reached the maximum cannot show that a later test ran it.

## Limits

- Use `-O0`. Optimized code merges and moves blocks.
- Functions that no program references don't appear, so percentages are an upper bound. Generic procedures count once per instantiation.
- A process can have at most 32 Mi blocks and 64 modules.
- Windows, wasm and cross builds are rejected, like other sanitizers.
- Counts are saturating but not atomic, so threads can lose some.
- A run file keeps one list of block rows per test: a few hundred runs for a small test, and the report holds all of them until the run ends.

## Compile, run, ingest and report

1. **Compile.** After optimization, LLVM's `sancov-module` pass numbers every basic block (`trace-pc-guard` plus `pc-table`, level 2; `set_coverage_options` in `crates/jaic-llvm/src/lib.rs`). `-coverage` travels in the sanitizer list, so it shares the single-codegen-unit rule and `.dSYM` of sanitized builds.
2. **Run.** `crates/jaic-native/runtime/coverage.c` counts each block. At exit it writes `<dir>/<exe>.<pid>.cov` with un-slid addresses.
3. **Ingest.** `report.py ingest` maps blocks to lines through the DWARF line table (`llvm-dwarfdump`) and names function entries with `llvm-symbolizer`. It produces one JSON per source file. `jaic_sweep.py --coverage DIR` does this after each native run.
4. **Report.** `report.py report DIR` merges the JSON files and prints the table.

## Changing it

- To change granularity, edit `-sanitizer-coverage-level=` in `set_coverage_options`. The runtime and the tool assume one guard per pc-table row.
- The interpreter's line coverage is in `crates/jaic/src/interp/line_cover.rs`.
