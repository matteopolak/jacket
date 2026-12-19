# Changing `jacket test`

Notes for changing the code behind [`jacket test`](../../../tools/jacket-test.md).

## Making a change

- **A flag:** `TestArgs` in `crates/jacket/src/cli.rs`, read in `settings` in `crates/jacket/src/test/mod.rs`. With a `jacket.toml` key, add it to `test_settings!` in `crates/jacket-config/src/schema.rs` and to `editors/vscode/scripts/build.ts`.
- **A note:** `TestOptions::apply` and `skip_reason` in `options.rs`, then `jobs.rs` (`resolve`, `expectations`). List it in the table above.
- **A filter predicate:** `Parser::predicate` and `eval` in `filter.rs`, and `expr_selects` and `kinds_of` in `mod.rs`.
- **A kind of file test:** `Root::read` (`discover.rs`), a `Kind`, and a runner in `golden.rs`. Discovery is in `crates/jacket/src/test/discover.rs`.
- **A matcher:** add a `Matcher_Kind`, a constructor, and a case each in `holds`, `phrase` and `failure_message` in `stdlib/Extensions/Testing/matchers.jai`. Then add a passing and a failing line in `tests/matchers.jai`, and list it in the [book chapter](../../../book/testing.md#matchers).
- **Doc tests:** `crates/jacket/src/test/doctest.rs` holds the fence options and the generated program, and `doctest::reported_failures` reads failure reports. `shared.rs` builds cases of a root together. `crates/jaic-syntax/src/doc_comments.rs` decides what counts as a doc comment.
- **Coverage:** `coverage/` (`mod.rs`, `dwarf.rs`, `procedures.rs`, `report.rs`, `baseline.rs`, `html.rs`). Missing prepared inputs are in `prepare` in `crates/jacket/src/test/prerequisites.rs`. Add a `[[test.setup]]` to `jacket.toml` for a new setup.
- **Target selection:** update the shared policy in `jaic::target` and the option metadata in `jaic-cli-args`, then exercise `crates/jacket/tests/forwarded_targets.rs`. Keep selection and build and runner behaviour in the same regression. The listing view is chosen in `test/build.rs`, apart from the shared compiler argument and target policy.
- **Scheduling, processes, output:** `jobs.rs`, `exec.rs`, `report.rs`. Watching is `watch.rs`, and snapshot review is `review.rs`.
- The standard library folder is chosen by `stdlib_dir` in `crates/jacket/src/test/mod.rs`.
- Run the runner's unit tests with `cargo test -p jacket`, and the Testing module's with `jacket test` in `stdlib/Extensions/Testing`.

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

Listing a root compiles it in the interpreter. The result does not depend on the target OS or the part of a split. `--list` and `--check-only` keep what the Discovery plugin found in the store, as a `.listing` file named like the root's dependency entry. A second `--check-only --os <os>` (or another `--partition`) over unchanged sources then finds the tests without compiling.

The entry holds the tests and cases and a SHA-256 of every source file the compile read. It is used only while the dependency entry exists and every one of those files hashes the same.

- A changed compiler, standard library path, flag or test file list names another entry.
- A file modified within two seconds of the compile's start is not trusted, and no entry is written.
- A run that measures coverage always compiles.
- A change that adds a file the compile never read (a module that now shadows an earlier import folder) can leave a wrong listing. Remove the store's `.listing` files to clear it.

## Stopping a run

`jacket` calls `jaic_toolchain::stop_with_parent::install` first thing in `main`, so every command takes the programs it started with it, not only `jacket test`. On Unix `jacket` leads a process group of its own unless it is the terminal's foreground job, so what it starts inherits the group. `SIGINT`, `SIGTERM` and `SIGHUP` kill every process group `exec::spawn_command` recorded with `track`, send `SIGTERM` to the group `jacket` leads (`SIGKILL` after two seconds), then exit with `128 + signal`. On Windows `jacket` joins a job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so the programs end however `jacket` does, including from Task Manager; Ctrl+C, Ctrl+Break and a closing console end `jacket`. The tests are `crates/jaic-toolchain/tests/stop_with_parent.rs` (Windows) and `crates/jacket/tests/stopped_run_children.rs` (Unix).
