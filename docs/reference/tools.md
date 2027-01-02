# Tools

`jacket` is the one command for the toolchain: it fronts the compiler (`jaic`), the linter (`jailint`), the formatter (`jaifmt`) and the language server (`jailsp`), and adds projects, tests, benchmarks and documentation. Each page lists a command's flags from its own `--help`.

```text
jacket <COMMAND>
```

A command `jacket` does not know runs `jacket-<command>` from `PATH`, as `cargo` does.

## Building

### Compiling

`jaic` compiles, checks and runs Jai programs. `jacket build`, `check` and `run` pass the flags of `jaic` through untouched (single-dash, as in `jacket build -o -exe app main.jai`) and add the project: with no `.jai` file named they build `[project] entry` from the nearest `jacket.toml` (else `build.jai`, `first.jai`, `main.jai`, `src/main.jai` or `module.jai`), and `[experimental]` settings become `jaic` flags unless you pass them. [The `jaic` command line](../tools/cli.md) says how the flags fit together.

#### Commands

| Command | Meaning |
| --- | --- |
| `jacket build` | Compile a program: `jaic <args>`, flags untouched |
| `jacket check` | Type-check without writing anything: `jaic -check <args>` |
| `jacket run` | Build, then run the program; arguments after `--` go to it (`-interp` runs it in jaic, `--bin NAME` picks one of several programs) |
| `jacket debug` | Build the program and debug it: a Debug Adapter Protocol server on the standard streams, for an editor (needs `lldb-dap`; arguments after `--` go to the program; `--test` debugs one test, chosen as `jacket test` chooses) |
| `jacket watch` | Build, then build again whenever a `.jai` file changes (`--debug-meta` keeps one debugger session across the builds) |
| `jacket clean` | Remove the project's output folder (`target/`); `--dry-run` shows what it holds |
| `jacket jaic` | Run `jaic` with exactly these arguments |

`jacket debug` serves an editor's debugger: [debugging a program](../tools/debugging-programs.md).

#### jaic

jaic: compile, check and run Jai programs

```text
jaic [options] file.jai [options] [+Plugin [plugin options...]]... [- metaprogram args...] [-- program args...]
```

By default jaic builds a native executable. Options may come before or after the file.

##### Modes

| Option | Meaning |
| --- | --- |
| `-check` | compile the program without running or writing anything |
| `-interp` | run `main` in the interpreter (arguments after `--` go to the program) |
| `-deps` | like -check, then print every file the compile read, one per line: the sources and the files compile-time code opened |

##### Program

| Option | Meaning |
| --- | --- |
| `-run "code"` | run the code at compile time, as a `#run` (repeatable) |
| `-no_dce` | type-check unreferenced module code too |
| `-check_unused_in <dir>` | type-check unreferenced code of the modules under &lt;dir&gt; too, as of the program's own files |
| `-module_entry` | the file is a module's entry: its `#module_parameters` take their defaults |
| `-no_check` | accepted and ignored: jaic does not run the Check plugin unless asked |
| `-no_check_bindings` | set CHECK_BINDINGS=false on a +Check plugin, if there is one |
| `-os <os>` | target OS: linux, windows, macos, ios, wasm or android |
| `-cpu <cpu>` | target CPU: x64 or arm64 |
| `-target <triple>` | build for an LLVM target triple (overrides -os and -cpu) |
| `-import_dir <dir>` | also look for modules in &lt;dir&gt; (repeatable; short form -I) |
| `-package_import_dir <package>=<dir>` | also look for modules in &lt;dir&gt;, for the files under &lt;package&gt; only (repeatable) |
| `-bindings_dir <platform>=<dir>` | a build of a library's bindings, used when the target is &lt;platform&gt; (repeatable) |
| `-pinned_binding <library>` | never use the build of &lt;library&gt; that the installation ships (repeatable) |
| `-add "code"` | add the code to the target program (repeatable) |

##### Output (building only)

| Option | Meaning |
| --- | --- |
| `-exe <name>` | the executable's name; it may include a directory and extension (`-exe build/app.exe`). A bare name goes in the current directory |
| `-output_path <dir>` | the directory the executable is written to |
| `-intermediate_path <dir>` | the directory object files (and IR or bitcode) are written to, instead of beside the executable |
| `-build_settings <table>` | the build's settings as a TOML inline table, braces optional (`profile = "release", opt-level = 2`), which the flags below then change; jacket leaves the braces out because `AppKit` parses a `{` argument as a property list; `apply_build_profile` from `Extensions/Build_Profile` gives them to a workspace |
| `-o, -optimized` | optimized build (LLVM O2) without stack traces or runtime checks |
| `-od, -optimized_debug` | lightly optimized build (LLVM O1) that keeps stack traces and checks |
| `-very_debug` | unoptimized build with every runtime check on |
| `-O0, -O1, -O2, -O3` | pick the LLVM optimization level directly |
| `-emit_ir <file.ll>` | also write the LLVM IR |
| `-no_debug_info` | leave out native debug information |
| `-no_runtime_checks` | leave out stack traces and the bounds, null-pointer, overflow and cast checks, as -o does, at any optimization level (`-O3 -no_runtime_checks`) |
| `-no_inline` | do not inline procedures |
| `-no_split` | generate code as one module instead of several |
| `-backend <name>` | the code generator: direct (the default for unoptimized builds) or llvm (the default for optimized ones); what the default cannot build goes to llvm |
| `-unoptimized_backend <name>` | the code generator of unoptimized builds when `-backend` names none: what `-backend` takes; optimized builds stay with llvm (a metaprogram's optimization counts). The test suite runs with direct this way (`JACKET_TEST_BACKEND`) |
| `-shared` | build a shared library of what `#program_export` marks instead of an executable (it needs no `main`); name it with `-exe` |
| `-no_backtrace_on_crash` | leave the crash handler out of the program |
| `-backtrace_on_crash` | install the crash handler (a metaprogram's setting wins; -no_backtrace_on_crash overrides) |
| `-linker <program>` | link with this program instead of the one found for the target (also JAIC_LINKER) |
| `-sysroot <dir>` | the C library folder a cross link uses (also JAIC_SYSROOT) |
| `-compiler_rt <file>` | the compiler builtins archive a freestanding link uses (also JAIC_COMPILER_RT) |
| `-link_arg <argument>` | an argument for the linker; repeat it for each argument. `--gc-sections`, `--no-gc-sections`, `--entry=SYM`, `-z stack-size=N` and `-rpath` are translated for the linker in use (`/OPT:REF` for `link.exe`); any other argument reaches it as written |
| `-sanitize <list>` | address, undefined and/or fuzzer, comma-separated |
| `-coverage` | record line and function coverage (`tools/coverage/report.py`) |
| `-deps_file <file>` | after the compile, write the files it read to the file, as -deps lists them |
| `-emit_references <file>` | with -check, write one JSON line to the file for each use, in the program's own files, of a standard library declaration (its module, name, kind and where it is declared and used) |
| `-no_workspace_output` | (-interp only) do not write what a metaprogram's workspaces ask for |
| `-codegen_units <n>` | generate code as exactly &lt;n&gt; modules (0: automatic; 1 is -no_split; only a build uses it, and not with -backend direct) |

##### Plugins

| Option | Meaning |
| --- | --- |
| `+Name` | run the metaprogram plugin module Name. Every argument after it, up to the next +Name, `-` or `--`, is that plugin's own option. Module parameters go in the name: '+Check(CHECK_BINDINGS=false)' (quote it in a shell). With -interp the program they compile is run. |
| `-` | the rest is for the metaprogram (`compiler_get_command_line`) |
| `--` | the rest is for the program (-interp only) |

##### Diagnostics and output

| Option | Meaning |
| --- | --- |
| `-timings_raw` | print the wall time of each phase as `jaic-timing:` lines, for tools |
| `-cache_stats` | print each imported module as `cached` or `rerun <reason>`: what a module cache could not serve |
| `-no_color` | no colour in diagnostics |
| `-msvc_format` | one `path(line,col): error: message` line per diagnostic |
| `-A <code>` | allow a warning or rule: print nothing (a code, a rule, a category, `compiler`, or `warnings` for all; `jacket explain` lists the codes) |
| `-W <code>` | warn about a code or rule (the default) |
| `-D <code>` | deny a warning or rule: print it as an error and fail (`-D warnings` for all) |
| `-quiet` | print nothing but errors (no build status either) |
| `-verbose` | say what is being done |
| `-h, -help, --help` | print this help |
| `-V, -version, --version` | print the version |
| `-print_stdlib` | print the standard library folder jaic uses and exit |
| `-completions <shell>` | print a completion script for bash, zsh or fish, and exit |
| `-doc_comments <dir>` | print the doc comments of the library in &lt;dir&gt; as records, for `jacket test`; -import_dir folders are searched for the modules it imports |
| `-doc_gaps <dir>` | print which public declarations of the library in &lt;dir&gt; have docs and an example; -import_dir folders are searched for the modules it imports |
| `-doc_model <dir>` | print the documentation of the library in &lt;dir&gt; (items, signatures, docs) as JSON, with what its public top-level `#insert`s declare (compiled once with default module parameters), for `jacket doc` |
| `-procedures <dirs>` | print every procedure with a body below the folders &lt;dirs&gt; (a path list) as records, and the line ranges of their `@Test` and `@Bench` procedures, for `jacket test --coverage`; `-os` and `-cpu` pick the `#if` branches |
| `--color <when>` | colour in diagnostics: auto, always or never |
| `-profile` | count what the interpreter runs per procedure and print the busiest |
| `-profile_runs` | print the compile-time runs (#run, constants, metaprograms) by the work they did |
| `-run_budget <steps>` | steps (loop iterations and calls) one compile-time run may execute before it fails (default 1000000000; 0: no limit) |
| `-debug_compile_time[=<stdio\|PORT>]` | serve a debugger for compile-time code (#run, metaprograms) on 127.0.0.1, or as =stdio, or on =PORT, and wait for a Debug Adapter Protocol client (docs/tools/debugging-compile-time-code.md) |

##### Performance

| Option | Meaning |
| --- | --- |
| `-j, --jobs <n>` | run n compiles (or tests) at once (default: one per CPU) |

##### Compile speed

| Option | Meaning |
| --- | --- |
| `-module_units` | divide an optimized build into one code module per source folder, so that with -cache the next build only optimizes the modules an edit changed |
| `-threads <n>` | threads in the pool that code generation and other parallel work share (default: one per core) |
| `-parse_threads <n>` | threads that parse files ahead of the checker (0 parses serially) |
| `-serial_parse` | parse every file on the checking thread |
| `-cache <dir>` | keep what the compiler learns about the library in this folder between runs, so the next compile of a program that uses it starts from it (removed with `jacket clean`) |

##### Environment

| Variable | Meaning |
| --- | --- |
| `JAIC_MEMORY_LIMIT=<bytes\|nK\|nM\|nG>` | stop with exit status 120 once that much is allocated |
| `JAIC_DIAGNOSTICS=plain\|ascii\|unicode` | diagnostic layout (default: by terminal) |
| `NO_COLOR, FORCE_COLOR, CLICOLOR_FORCE` | turn colour off or on |

Exit status: 0 success, 1 the program failed to compile, an input file cannot be read or a runtime error stopped it (`-interp` otherwise exits with the program's own status), 2 a command-line mistake, 3 a build found no `main` to make an executable from, 4 a native build with a jaic that has no native backend, 120 the memory limit, 121 native code crashed under the interpreter, 101 an internal compiler error

`--target NAME` builds for a `[target.NAME]` of `jacket.toml` or a built-in board; `jacket toolchain` lists them and what each needs ([toolchains](../book/other-targets.md#toolchains)).

List the targets `--target` accepts with the linker, libraries and runner each needs, and check that this machine has them

```text
jacket toolchain [COMMAND]
```

##### Commands

| Command | Meaning |
| --- | --- |
| `check` | Exit with a failure when something a target needs is missing, saying how to get it |
| `add` | Fetch what no package manager provides, into jacket's cache: a Linux target's sysroot (pinned Debian packages) or a freestanding target's compiler builtins (built with the installed clang). This is the only command that downloads |
| `list` | Show what the cache holds for each target |
| `remove` | Delete what the cache holds for targets, or all of it |

##### Options

| Option | Meaning |
| --- | --- |
| `-h, --help` | Print help |

### Creating a project

`jacket new` makes a directory with a `jacket.toml` and a `main.jai`; `jacket init` does the same in the current directory. Both start a git repository unless the folder is already in one.

#### jacket new

Create a project in a new directory

```text
jacket new [OPTIONS] <NAME>
```

##### Arguments

| Argument | Meaning |
| --- | --- |
| `<NAME>` | Directory and project name |

##### Options

| Option | Meaning |
| --- | --- |
| `--lib` | A library (module.jai) instead of a program |
| `--no-git` | Do not start a git repository (one is started unless the folder is already in one) |
| `-h, --help` | Print help |

#### jacket init

Create a project in the current directory

```text
jacket init [OPTIONS]
```

##### Options

| Option | Meaning |
| --- | --- |
| `--lib` | A library (module.jai) instead of a program |
| `--no-git` | Do not start a git repository (one is started unless the folder is already in one) |
| `-h, --help` | Print help |

## Checking

### Linting

`jacket lint` runs `jailint` with the project's `[lint]` settings; its flags are those of `jailint`. [Lint rules](lint-rules.md) lists every rule, and [jailint](../tools/jailint.md) says how to configure and silence them.

jailint: Lints the current project's inclusion graph, or the files under explicit paths.

```text
jailint [options] [paths...]
```

#### Options

| Option | Meaning |
| --- | --- |
| `--fix` | Apply the fixes that are safe to apply automatically |
| `--config <file>` | Settings file (default: the nearest jacket.toml) |
| `-A <rule>` | Allow a rule or a compiler warning (repeatable; `all` for every rule) |
| `-W <rule>` | warn on a rule or a compiler warning |
| `-D <rule>` | deny a rule; `-D warnings` makes every warning an error |
| `--max-nesting <n>` | Blocks `excessive_nesting` allows (default: `[lint] max-nesting` in `jacket.toml`, else 6) |
| `--lifetime-mode <must\|strict>` | Lifetime proof mode (default: [lint.lifetimes] mode, else must) |
| `--compile-time-budget <steps>` | Steps (loop iterations and calls) one compile-time evaluation may run before it fails (default: 100000000; 0: no limit) |
| `--check-time-limit <seconds>` | Seconds each program may take to check before its check stops with partial results; every program gets the whole limit, and the run as a whole has none (default: no limit; 0: no limit) |
| `--manifest <file>` | Write JSON source-check coverage and actual target contexts |
| `--context <program file>` | Check an enclosing program; report only the requested paths |
| `--library` | With `--context`: report a declaration of the requested files that nothing outside them uses |
| `--checked-files <file>` | Write the actual checked paths, one per line |
| `--allow-incomplete` | Count programs that do not compile on this target without failing the run |
| `--list` | List the rules and their default levels |
| `-v, --verbose` | Show each program as it is compiled |
| `-h, --help` | print this help |
| `-V, --version` | print the version |
| `<paths>` | Files or folders to scan explicitly; without paths, use the project's entrypoints |

#### Program

| Option | Meaning |
| --- | --- |
| `-os <os>` | target OS: linux, windows, macos, ios, wasm or android |
| `-cpu <cpu>` | target CPU: x64 or arm64 |
| `-target <triple>` | build for an LLVM target triple (overrides -os and -cpu) |
| `-import_dir <dir>` | also look for modules in &lt;dir&gt; (repeatable; short form -I) |
| `-package_import_dir <package>=<dir>` | also look for modules in &lt;dir&gt;, for the files under &lt;package&gt; only (repeatable) |
| `-bindings_dir <platform>=<dir>` | a build of a library's bindings, used when the target is &lt;platform&gt; (repeatable) |
| `-pinned_binding <library>` | never use the build of &lt;library&gt; that the installation ships (repeatable) |
| `-add "code"` | add the code to the target program (repeatable) |

#### Performance

| Option | Meaning |
| --- | --- |
| `-j, --jobs <n>` | run n compiles (or tests) at once (default: one per CPU) |

#### Diagnostics and output

| Option | Meaning |
| --- | --- |
| `--color <when>` | colour in diagnostics: auto, always or never |

Exit status: 0 when nothing at level `deny` was found, 1 when something was, 2 on a usage or configuration error.

### Formatting

`jacket fmt` runs `jaifmt` on the project with its `[format]` settings; its flags are those of `jaifmt`. [Format rules](../tools/jaifmt-rules.md) shows what each setting does.

Formats Jai source files in place. Directories are searched recursively for *.jai files.

Exit status: 0 success, 1 files would change (--check), 2 errors. With --is-ignored: 0 the file is ignored by the config's ignore list, 1 it is formatted, 2 errors.

```text
jaifmt [OPTIONS] [PATHS]...
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `[PATHS]...` | Files or directories to format |

#### Options

| Option | Meaning |
| --- | --- |
| `--[no-]check` | Do not write; list the files that would change and exit with 1 |
| `--[no-]stdin` | Format standard input to standard output |
| `--range <START:END>` | With --stdin: format only the top-level statements the byte range START:END touches and copy the rest unchanged |
| `--config <FILE>` | Use this jacket.toml instead of the nearest one |
| `--is-ignored <FILE>` | Print nothing; exit 0 when FILE is ignored by the nearest config's ignore list, 1 when it is not (for editors) |
| `--set <KEY=VALUE>` | Set one [format] key, written as in jacket.toml (--set indent-width=2); implies --no-config |
| `--[no-]no-config` | Read no jacket.toml: start from the defaults, then --config and --set. Nothing is ignored, since the caller chooses the files |
| `-v, --[no-]verbose` | Report every file, a summary, and lines over max-width |
| `-j, --jobs <N>` | Format this many files at once [default: the number of cores] |
| `--color <COLOR>` | Colour errors; auto means on a terminal, unless NO_COLOR is set [possible values: auto, always, never] |
| `-h, --help` | Print help |
| `-V, --version` | Print version |

### Language server

`jacket lsp` runs `jailsp`, which editors start for diagnostics, completion and navigation.

```text
jailsp [--stdio] [--untrusted]
```

The Jai language server. An editor starts it and exchanges Language Server Protocol messages with it over stdin and stdout; it takes no files on the command line.

#### Options

| Option | Meaning |
| --- | --- |
| `--stdio` | talk over stdin and stdout (the default and only transport) |
| `--untrusted` | start without workspace trust: run no compile-time code (`#run`, build metaprograms, computed `#insert`) from the workspace until the client sends `jai/setTrusted` with `{"trusted": true}` |
| `--help, -h` | show this text |
| `--version, -V` | show the version |

To check a file from a terminal, use `jaic file.jai -check`; for lints, `jailint file.jai`.

### Explaining diagnostics

Every diagnostic carries a code; `jacket explain <code>` says what it means and how to fix it.

Explain a diagnostic code such as `type-mismatch`; without one, list them all

```text
jacket explain [CODE]
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `[CODE]` | The code in `error[code]` |

#### Options

| Option | Meaning |
| --- | --- |
| `-h, --help` | Print help |

### Debugger visualizers

`jacket debugger` prints where the LLDB, GDB and natvis visualizers are and the line that loads each. [Debugger visualizers](../targets/debugger-visualizers.md) shows what they display.

Print where the debugger visualizers are and the line that loads each (LLDB, GDB, natvis)

```text
jacket debugger
```

#### Options

| Option | Meaning |
| --- | --- |
| `-h, --help` | Print help |

### Migrating old code

`jacket migrate` rewrites code written for an older Jai to the current language. It prints the diff, and `--apply` writes it when git could give every file back. [jacket migrate](../tools/jacket-migrate.md) lists the migrations and how to add one.

Rewrite code written for an older Jai to the current language (prints the diff; `--apply` writes it)

```text
jacket migrate [OPTIONS] [PATHS]...
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `[PATHS]...` | Files or folders to migrate (default: the project, else the current directory) |

#### Options

| Option | Meaning |
| --- | --- |
| `--apply` | Write the changes; without it nothing is written |
| `--only <NAME>` | Run only this migration, even an ambiguous one (repeatable; `--list` names them) |
| `--list` | List the migrations |
| `--allow-dirty` | Write files that have uncommitted changes |
| `--allow-no-vcs` | Write files that are not in a git repository |
| `-h, --help` | Print help |

### Dependencies

`jacket dep` manages git submodules pinned in the `[dependencies]` of `jacket.toml`, with version ranges and a release-age policy. The [dependencies chapter](../book/dependencies.md) shows how to use it, and [C and C++ libraries](../tools/c-libraries.md) lists the ones it adds by name.

Manage git dependencies pinned in `jacket.toml`

```text
jacket dep <COMMAND>
```

#### Commands

| Command | Meaning |
| --- | --- |
| `add` | Add a dependency: a git repository as a submodule, or a library jacket builds, and its entry in `[dependencies]` |
| `remove` | Remove a dependency: its submodule, folder and entry |
| `list` | Show each dependency's pin and whether it is checked out |
| `update` | Move dependencies to what their entries now allow |
| `sync` | Check out every pinned commit, as after a fresh clone, and fetch and build the libraries the program imports |
| `search` | List the libraries jacket can build, with their tested versions |
| `check` | Verify `jacket.toml` and the gitlinks agree and no tag has moved (for CI) |
| `init` | Adopt the submodules already under the module folders |

#### Options

| Option | Meaning |
| --- | --- |
| `-h, --help` | Print help |

## Testing and documenting

### Testing

`jacket test` builds the `@Test` procedures once and runs each in its own process. [jacket test](../tools/jacket-test.md) covers filters, coverage and the test library.

Build the tests once, then run each in its own process (`-os`/`-cpu` as in jaic; flags after `--` go to jaic)

```text
jacket test [OPTIONS] [FILTER]... [-- <FLAGS>...]
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `[FILTER]...` | Run the tests whose name contains one of these; `test/subtest` runs one subtest |
| `[FLAGS]...` | Flags for jaic, after `--` |

#### Options

| Option | Meaning |
| --- | --- |
| `--exact` | Filters are whole names, not parts of names |
| `-E, --filter-expr <EXPR>` | Run the tests a filter expression selects, as `module(Sort) and not kind(property)`; with FILTERs, the tests both select (predicates: test, module, file, kind, all, none) |
| `--list` | Print the tests (and benchmarks) instead of running them |
| `--list-target` | With `--list`: discover the selected target's compile-time cases instead of the host's |
| `--roots` | Print the test roots (the folders `[test] paths` expands to, narrowed by the current directory), one per line, and nothing else |
| `--deps` | With `--list`: print the source files the test programs read (what `jaic -deps` prints for each), instead of the tests |
| `--changed <FILE>` | Run only the tests a change to FILE can affect: those whose programs read it (as `--list --deps` shows), the tests of a root it adds an unlisted file to, and tests whose program does not compile. Repeat it for each changed file; it applies before `--partition` |
| `--coverage` | Report which lines of the code the tests ran (unit tests, golden programs and doc examples), and write them as lcov |
| `--coverage-out <FILE>` | Where `--coverage` writes its report [default: lcov.info or coverage.html in target/out/coverage] |
| `--coverage-format <COVERAGE_FORMAT>` | The report's format Possible values: - lcov: lcov's text format, with line counts and procedures - html: One self-contained page: modules, files and the source with the count of each line [default: lcov] |
| `--coverage-by <COVERAGE_BY>` | What a row of the printed table is Possible values: - file - module: The nearest folder with a `module.jai` [default: file] |
| `--coverage-baseline <FILE>` | Fail when a module (or the total) covers fewer lines than this recorded baseline by more than `--coverage-margin` |
| `--coverage-margin <POINTS>` | Percentage points a module may lose against `--coverage-baseline` [default: 0.5] |
| `--coverage-record <FILE>` | Record this run's lines per module as a baseline |
| `--coverage-summary <FILE>` | Add a markdown table of the modules to this file (`$GITHUB_STEP_SUMMARY`) |
| `--coverage-include <DIR>` | Also report the code below this folder (repeatable); by default the test roots and the folders of `-import_dir` |
| `--watch` | Run again whenever a `.jai` file of the tests or the code they import changes |
| `-j, --jobs <N>` | Tests run at once, as jaic's -j [default: the machine's threads] |
| `--timeout <SECONDS>` | Seconds before a test without `@Timeout` is killed; 0 for no limit [default: 120] |
| `--retries <N>` | Run a failed test again up to N times; one that then passes is FLAKY |
| `--fail-fast` | Start no more tests after the first failure |
| `--no-fail-fast` | Run every test even when a profile sets `fail-fast` |
| `--no-capture` | Show the tests' output as it is written (runs one test at a time) |
| `--no-isolation` | Run a root's tests in one process instead of one process each |
| `--allow-missing-prerequisites` | Skip, instead of failing, the tests whose test-driver probe library is missing or does not build |
| `-q, --quiet` | Print only the tests that fail, time out or are flaky, then the summary |
| `--format <FORMAT>` | `human` text, or `json`: one event per line on standard output Possible values: - human - json:  One JSON object per event on standard output [default: human] |
| `--junit <FILE>` | Also write the results as `JUnit` XML |
| `--partition <SPEC>` | Run one part of the tests: `hash:K/N` (by name), `count:K/N` (by position) or `time:K/N` (parts of about equal time, from `--partition-times`) |
| `--partition-times <FILE>` | A JSON object of seconds per test name, which `--partition time:K/N` balances the parts by |
| `--partition-reserve <K=SECONDS>` | Seconds part K spends on other work, `K=SECONDS`, which `--partition time:K/N` counts before it deals the tests (repeatable) |
| `--interp` | Run the tests in jaic's interpreter |
| `--os <OS>` | Target OS, as jaic's -os (also spelt `-os`) [possible values: linux, windows, macos, ios, wasm, android] |
| `--cpu <CPU>` | Target CPU, as jaic's -cpu (also spelt `-cpu`) |
| `--runner <COMMAND>` | Command that runs test programs built for another target (`node tools/wasi_run.ts`) |
| `--target <NAME>` | A `[target.NAME]` of jacket.toml or an LLVM triple: builds for it, and runs the tests with its runner unless `--runner` is given |
| `--needs <LIST>` | Capabilities this machine has, for tests with `@Needs` (`network,gpu`); `JACKET_NEEDS` adds to it |
| `--profile <NAME>` | Build with profile NAME (`debug`, `release`, `bench` or a `[profile.NAME]`), and lay `[test.profile.NAME]` over `[test]` when there is one [default: debug; bench for `jacket bench`] |
| `--release` | Build with the `release` profile: `--profile release` |
| `--print-profile` | Print the build profile's settings and the jaic flags they become, and run nothing |
| `--path <DIR>` | Test the `tests/` of these folders instead of the project's |
| `--doc` | Run only the doc tests: the `jai` code blocks in a library's doc comments |
| `--check-only` | Only type-check the tests and doc examples, without building or running them: with `--os`, those for that target from any machine |
| `--no-doc` | Leave the doc tests out |
| `--keep-temp` | Keep every test's temporary folder (failed tests keep theirs anyway) |
| `--accept` | Write what golden and compile-fail tests printed into the expected output at the end of their files, and keep the snapshots that differ or are new |
| `--create-missing` | Write the missing expected diagnostics of compile-fail tests from what the compiler printed, and change nothing else (missing ones fail otherwise) |
| `--review` | Go through the pending `.snap.new` snapshots one by one (only lists them without a terminal) |
| `--seed <N>` | The seed property tests start from [default: random for each run, shown with a failure] |
| `-h, --help` | Print help (see a summary with '-h') |

### Benchmarking

`jacket bench` builds the `@Bench` procedures optimized and measures them. [jacket bench](../tools/jacket-bench.md) covers baselines and comparisons.

Build and measure the `@Bench` procedures (optimized by default; the options of `test` select and build them)

```text
jacket bench [OPTIONS] [FILTER]... [-- <FLAGS>...]
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `[FILTER]...` | Run the tests whose name contains one of these; `test/subtest` runs one subtest |
| `[FLAGS]...` | Flags for jaic, after `--` |

#### Options

| Option | Meaning |
| --- | --- |
| `--exact` | Filters are whole names, not parts of names |
| `-E, --filter-expr <EXPR>` | Run the tests a filter expression selects, as `module(Sort) and not kind(property)`; with FILTERs, the tests both select (predicates: test, module, file, kind, all, none) |
| `--list` | Print the tests (and benchmarks) instead of running them |
| `--list-target` | With `--list`: discover the selected target's compile-time cases instead of the host's |
| `--roots` | Print the test roots (the folders `[test] paths` expands to, narrowed by the current directory), one per line, and nothing else |
| `--deps` | With `--list`: print the source files the test programs read (what `jaic -deps` prints for each), instead of the tests |
| `--changed <FILE>` | Run only the tests a change to FILE can affect: those whose programs read it (as `--list --deps` shows), the tests of a root it adds an unlisted file to, and tests whose program does not compile. Repeat it for each changed file; it applies before `--partition` |
| `--coverage` | Report which lines of the code the tests ran (unit tests, golden programs and doc examples), and write them as lcov |
| `--coverage-out <FILE>` | Where `--coverage` writes its report [default: lcov.info or coverage.html in target/out/coverage] |
| `--coverage-format <COVERAGE_FORMAT>` | The report's format Possible values: - lcov: lcov's text format, with line counts and procedures - html: One self-contained page: modules, files and the source with the count of each line [default: lcov] |
| `--coverage-by <COVERAGE_BY>` | What a row of the printed table is Possible values: - file - module: The nearest folder with a `module.jai` [default: file] |
| `--coverage-baseline <FILE>` | Fail when a module (or the total) covers fewer lines than this recorded baseline by more than `--coverage-margin` |
| `--coverage-margin <POINTS>` | Percentage points a module may lose against `--coverage-baseline` [default: 0.5] |
| `--coverage-record <FILE>` | Record this run's lines per module as a baseline |
| `--coverage-summary <FILE>` | Add a markdown table of the modules to this file (`$GITHUB_STEP_SUMMARY`) |
| `--coverage-include <DIR>` | Also report the code below this folder (repeatable); by default the test roots and the folders of `-import_dir` |
| `--watch` | Run again whenever a `.jai` file of the tests or the code they import changes |
| `-j, --jobs <N>` | Tests run at once, as jaic's -j [default: the machine's threads] |
| `--timeout <SECONDS>` | Seconds before a test without `@Timeout` is killed; 0 for no limit [default: 120] |
| `--retries <N>` | Run a failed test again up to N times; one that then passes is FLAKY |
| `--fail-fast` | Start no more tests after the first failure |
| `--no-fail-fast` | Run every test even when a profile sets `fail-fast` |
| `--no-capture` | Show the tests' output as it is written (runs one test at a time) |
| `--no-isolation` | Run a root's tests in one process instead of one process each |
| `--allow-missing-prerequisites` | Skip, instead of failing, the tests whose test-driver probe library is missing or does not build |
| `-q, --quiet` | Print only the tests that fail, time out or are flaky, then the summary |
| `--format <FORMAT>` | `human` text, or `json`: one event per line on standard output Possible values: - human - json:  One JSON object per event on standard output [default: human] |
| `--junit <FILE>` | Also write the results as `JUnit` XML |
| `--partition <SPEC>` | Run one part of the tests: `hash:K/N` (by name), `count:K/N` (by position) or `time:K/N` (parts of about equal time, from `--partition-times`) |
| `--partition-times <FILE>` | A JSON object of seconds per test name, which `--partition time:K/N` balances the parts by |
| `--partition-reserve <K=SECONDS>` | Seconds part K spends on other work, `K=SECONDS`, which `--partition time:K/N` counts before it deals the tests (repeatable) |
| `--interp` | Run the tests in jaic's interpreter |
| `--os <OS>` | Target OS, as jaic's -os (also spelt `-os`) [possible values: linux, windows, macos, ios, wasm, android] |
| `--cpu <CPU>` | Target CPU, as jaic's -cpu (also spelt `-cpu`) |
| `--runner <COMMAND>` | Command that runs test programs built for another target (`node tools/wasi_run.ts`) |
| `--target <NAME>` | A `[target.NAME]` of jacket.toml or an LLVM triple: builds for it, and runs the tests with its runner unless `--runner` is given |
| `--needs <LIST>` | Capabilities this machine has, for tests with `@Needs` (`network,gpu`); `JACKET_NEEDS` adds to it |
| `--profile <NAME>` | Build with profile NAME (`debug`, `release`, `bench` or a `[profile.NAME]`), and lay `[test.profile.NAME]` over `[test]` when there is one [default: debug; bench for `jacket bench`] |
| `--release` | Build with the `release` profile: `--profile release` |
| `--print-profile` | Print the build profile's settings and the jaic flags they become, and run nothing |
| `--path <DIR>` | Test the `tests/` of these folders instead of the project's |
| `--doc` | Run only the doc tests: the `jai` code blocks in a library's doc comments |
| `--check-only` | Only type-check the tests and doc examples, without building or running them: with `--os`, those for that target from any machine |
| `--no-doc` | Leave the doc tests out |
| `--keep-temp` | Keep every test's temporary folder (failed tests keep theirs anyway) |
| `--accept` | Write what golden and compile-fail tests printed into the expected output at the end of their files, and keep the snapshots that differ or are new |
| `--create-missing` | Write the missing expected diagnostics of compile-fail tests from what the compiler printed, and change nothing else (missing ones fail otherwise) |
| `--review` | Go through the pending `.snap.new` snapshots one by one (only lists them without a terminal) |
| `--seed <N>` | The seed property tests start from [default: random for each run, shown with a failure] |
| `--samples <N>` | Samples per benchmark, over `@Samples` [default: 50] |
| `--warmup <MS>` | Warm-up per benchmark in milliseconds, at least; it goes on until the time per iteration is steady [default: 100] |
| `--measure-ms <MS>` | Time to spend sampling each benchmark in milliseconds, over `@MinTime` [default: 1000] |
| `--resamples <N>` | Bootstrap resamples for the confidence intervals and the comparison [default: 100000] |
| `--noise-threshold <PCT>` | A change smaller than this many percent is noise [default: 2] |
| `--significance <P>` | A change counts when its p-value is below this [default: 0.05] |
| `--save-baseline <NAME>` | Write the results to `target/keep/bench-baselines/NAME.json` |
| `--baseline <NAME>` | Compare with the results saved as NAME and show the change per benchmark |
| `--max-regression <PCT>` | Exit 1 when a benchmark regressed (the change is significant and beyond the noise threshold) by more than PCT percent |
| `-h, --help` | Print help (see a summary with '-h') |

### Documentation

`jacket doc` builds API documentation as a static website, like this one. [jacket doc](../tools/jacket-doc.md) covers the `[doc]` settings and themes.

Build API documentation as a static website

```text
jacket doc [OPTIONS] [PATH] [-- <FLAGS>...]
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `[PATH]` | A library to document: a module (a folder with `module.jai`) or a folder of modules. Settings come from `[doc]` in its `jacket.toml` [default: `[doc] path` of the nearest `jacket.toml`, else that file's folder; the standard library outside a project] |
| `[FLAGS]...` | Flags for jaic, after `--`: every compiler run of the build takes them, after the project's own (`-import_dir` is the useful one) |

#### Options

| Option | Meaning |
| --- | --- |
| `--site-url <URL>` | Canonical site origin, over `[doc] url` |
| `--og-image <IMAGE>` | Social preview image URL or file, over `[doc] og_image` |
| `--stdlib` | Document the standard library, from inside a project too |
| `--out <DIR>` | Where to write the site [default: `out/doc` in the project's output folder] |
| `--emit-input <DIR>` | Also write the resolved JSON view model (including with --check) |
| `--theme <DIR>` | Theme source overrides, over `[doc] theme`; relative to the current directory |
| `--timings` | Print time spent building models, views, compiling the theme, rendering and writing |
| `--base-url <PATH>` | The path the site is served under, with the slashes around it (`/docs/jacket/`) [default: /] |
| `--name <NAME>` | The name in the header and page titles, over `[doc] name` [default: the folder's name] |
| `--version <VERSION>` | The version shown in the header [default: none] |
| `--logo <FILE>` | An SVG or PNG for the header and the page icon, over `[doc] logo` [default: none] |
| `--icon <FILE>` | An SVG or PNG for the page icon alone, over `[doc] icon` [default: the logo] |
| `--repo <URL>` | The repository's web address, over `[doc] repo`; Source links go to `<URL>/blob/<ref>/<file>` [default: none, and no Source links] |
| `--runtime <DIR>` | A browser compiler bundle you built (`tools/browser/build_scripting_wasm.py --output DIR`) to copy into the site in place of this jacket's own playground. The examples are then tested in that compiler under Node, given the library's own modules (an error without `node`) |
| `--no-playground` | Build the site without the playground: the Run buttons and the Playground page say it is not there, and nothing is downloaded |
| `--playground-url <URL>` | Where "open in playground" and the Playground link go, over `[doc] playground` [default: the site's own playground page] |
| `--source-ref <REF>` | The tag, branch or commit Source links point at [default: the checkout's commit] |
| `--module <NAME>` | Document only these modules (`String`, `Extensions/Http`); repeatable |
| `--check` | Build and check the links without writing the site or running the examples (the commands of the guides' `console` blocks still run) |
| `--accept` | Write what the commands of the guides' `console` blocks printed into the guides, and their colours beside them |
| `--no-test-examples` | Don't run the examples or the guides' `console` blocks. By default each example with a Run button is run the way the browser runs it (WebAssembly target), each console command is run, and the build fails when one fails or prints something else |
| `--allow-broken-links` | Report broken intra-doc links as warnings instead of failing |
| `-h, --help` | Print help |

## Setup

### Configuration

Settings live in the nearest `jacket.toml`; [jacket](../tools/jacket.md) lists its tables.

Show the configuration

```text
jacket config <COMMAND>
```

#### Commands

| Command | Meaning |
| --- | --- |
| `show` | Print the effective configuration |

#### Options

| Option | Meaning |
| --- | --- |
| `-h, --help` | Print help |

### Environment variables

Every environment variable `jaic`, `jacket`, `jailint` and the language server read. See [the environment registry](../tools/environment.md).

Path lists use the platform separator (`:` on Linux and macOS, `;` on Windows). An empty value counts as unset wherever a setting says so.

#### Settings

| Variable | Meaning | When unset | Read by |
| --- | --- | --- | --- |
| `ANDROID_HOME` | The Android SDK folder (the one with `build-tools` and `platforms`), whose `aapt2`, `zipalign` and `apksigner` package an APK. | `ANDROID_SDK_ROOT`, else no SDK: `jacket build --target android` stops and says how to get one | jacket |
| `ANDROID_NDK_HOME` | The root folder of the Android NDK (the one with `toolchains/llvm`), whose clang and lld link programs built for Android. | `ANDROID_NDK_ROOT`, else no NDK: an Android build stops and says how to get one | jaic, jacket |
| `ANDROID_NDK_ROOT` | The older name of `ANDROID_NDK_HOME`, read when that one is not set. | unset | jaic, jacket |
| `ANDROID_SDK_ROOT` | The older name of `ANDROID_HOME`, read when that one is not set. | unset | jacket |
| `JACKET_BINDGEN` | The compiled bindings generator `jacket dep sync` builds libraries with. | the `jaibindgen` beside `jacket` | jacket |
| `JACKET_CHECK_TIME_LIMIT` | Seconds one program check may take when the linter or language server runs compile-time code (`0`: no limit). CI sets it to `0`. | none | jailint, jailsp |
| `JACKET_IOS_IDENTITY` | The code-signing identity (a name such as `Apple Development: Your Name (TEAMID)`, or its SHA-1) that signs an app built for an iOS device. Jacket never makes certificates. | unset: `jacket build --target ios` stops and says how to name one (the simulator app is signed ad hoc and needs none) | jacket |
| `JACKET_IOS_PROFILE` | The provisioning profile (`.mobileprovision`) an app built for an iOS device carries and is signed with. The profile names the app's bundle identifier, the devices and the entitlements; download it from your Apple developer account. | `ios/embedded.mobileprovision` beside `jacket.toml` | jacket |
| `JACKET_LIBCLANG_PREFIX` | The LLVM install whose libclang `jacket` and the bindings generator load, when `LLVM_PREFIX` names none. A packaged toolchain can set it (the Nix package does on macOS): unlike `LLVM_PREFIX` it changes nothing about linking. | unset: the machine's | jacket |
| `JACKET_LLDB_DAP` | The `lldb-dap` that `jacket debug` controls the program with. | `lldb-dap` on `PATH`, then an LLVM install, then Xcode's | jacket |
| `JACKET_NO_UPDATE_CHECK` | Any non-empty value stops `jacket` and `jailsp` from looking for a newer release in the background and from telling you about one (docs/tools/update-notice.md). | unset | jacket, jailsp |
| `JACKET_OUTPUT_DIR` | Relocates the build output directory (the `native-libs/` lookup and `jacket test --coverage` reports follow it). A relative path is below the checkout the tools and standard library are in, not the working directory. | `target/` in the project | jaic, jacket |
| `JACKET_RECIPES` | A folder of recipe files (`<name>.toml`) that add to or replace the recipes jacket ships. | unset: only the recipes jacket ships | jacket, jaic |
| `JACKET_TARGET` | The target `jacket build`, `check`, `run`, `test` and `bench` build for when the command names none with `--target`, `-os` or `-cpu`: a name under `[target]` in `jacket.toml` or an LLVM triple. On a Windows machine with MinGW-w64 and no Visual Studio, `x86_64-pc-windows-gnu`. | this machine's | jacket |
| `JACKET_TARGET_DIR` | The project output folder `jacket build`, `run`, `test`, `bench` and `doc` write to (docs/tools/output-folder.md). A relative path is from the working directory. | `[output] dir`, else `target/` beside `jacket.toml` | jacket |
| `JACKET_TARGET_MAX_SIZE` | The size the output folder is kept under (`5 GiB`, `500 MB`; `0`: no limit). Least recently used entries go first. | `[output] max-size`, else `5 GiB` | jacket |
| `JACKET_TEST_DEPS_DIR` | The folder where `jacket test` keeps the source files each test program read, which `--changed` consults instead of compiling programs again. Point it at a cached folder in CI. | `jacket/test-deps` in the user cache folder | jacket |
| `JACKET_TEST_DLLS` | A path list of directories whose `.dll` files `jacket test` links next to each Windows test executable. | unset | jacket |
| `JAIC_AR` | The program that archives object files into a static library. | the system `ar`, or `llvm-ar`, a MinGW `ar` or `lib.exe` where that is needed | jaic |
| `JAIC_BACKEND` | The code generation library (`libjaic_backend`) a release `jaic` opens when a build writes native code. | the code generation library next to the `jaic` executable | jaic |
| `JAIC_CACHE_DIR` | Where `jaic` unpacks the helpers it embeds (the crash runtime). It must be writable; there is no other place. `jailsp` keeps the stdlib index in its `jailsp` folder, and runs without it when the folder cannot be written. | `$XDG_CACHE_HOME/jaic`, else the platform's user cache (`~/Library/Caches/jaic`, `~/.cache/jaic`) | jaic, jailsp |
| `JAIC_COMPILER_RT` | The compiler-rt builtins a freestanding build links: one archive. Also the `-compiler_rt` flag. | `lib/clang/<version>/lib/<triple>/libclang_rt.builtins.a` in the build's LLVM | jaic |
| `JAIC_DIAGNOSTICS` | The diagnostic layout: `plain`, `ascii` or `unicode`. | by terminal: `unicode` or `ascii` on one, `plain` otherwise | jaic, jailint |
| `JAIC_DSYM` | When set, a macOS debug build writes a `.dSYM` bundle instead of keeping its object files. | unset: macOS debug builds keep their object files for the debugger | jaic |
| `JAIC_ID_SCRAMBLE` | The same as `JAIC_SYM_SCRAMBLE`, for AST ids. | unset | jaic |
| `JAIC_LINKER` | The program that links executables and libraries. Empty counts as unset. Also the `-linker` flag. | the linker found for the target | jaic |
| `JAIC_MEMORY_LIMIT` | Stop with exit status 120 once this much memory is allocated: bytes, or a number with a `K`, `M` or `G` suffix; `0` turns every limit off. Child processes inherit it. | unset: the program's own `malloc` calls stop at the machine's physical memory | jaic |
| `JAIC_MOVE_REALLOC` | With the `move-realloc` build feature: make every `realloc` after the first `n` move its block and fill the old one with `0xDD`, to find code that keeps a pointer across a growth. `0` moves them all. | unset: a block grows in place when the allocator can | jaic |
| `JAIC_NATIVE_LIBS` | A path list of directories holding the prebuilt third-party native libraries (FreeType, mbedTLS, ...), replacing the default search. A folder that does not exist is an error. | `native-libs/<os>-<cpu>` beside the library, else under `target/` | jaic |
| `JAIC_PRELUDE` | The prelude file to load instead of the library's own, as a path (relative paths are taken from the library root). | the library's `prelude/module.jai`, else `Preload.jai` | jaic, jailint, jailsp |
| `JAIC_PROC_SCRAMBLE` | A seed that makes the compiler leave gaps between the procedure ids it hands out, so output that depends on procedure order rather than on the procedures changes (`tools/differential/determinism.py`). | unset | jaic |
| `JAIC_PROGRESS` | The build status lines: `off`, `plain` or `live`, whatever stderr is (`-quiet` still wins). | by terminal: a live status line on one, nothing otherwise | jaic, jacket |
| `JAIC_STDLIB` | The standard library directory; a relative path is taken from the working directory. `jacket test` also hands it, made absolute, to every `jaic` it starts. | the `stdlib/` next to the executable (through symlinks) | jaic, jacket, jailint, jailsp, tests |
| `JAIC_SYM_SCRAMBLE` | A seed that spreads the interner's symbol numbers apart, so output that depends on them rather than spellings changes (`tools/differential/determinism.py`). | unset | jaic |
| `JAIC_SYSROOT` | The Linux sysroot a cross build links against, and a runner's `{sysroot}` stands for. Also the `-sysroot` flag. | the system's cross packages, else the one `jacket toolchain add` fetched | jaic |
| `JAIC_TCPLISTEN` | Comma-separated `host:port` addresses a `-interp -os wasm` run listens on. Each becomes a pre-opened socket the program accepts connections from, numbered 3, 4, ... in order, and `LISTEN_FDS` holds how many there are (the convention of wasmtime's `--tcplisten`). | unset: a `-interp -os wasm` run has no sockets | jaic |
| `JAIC_TYPE_SCRAMBLE` | A seed that makes the type table leave gaps between the type ids it hands out, so output that depends on type order rather than on the types changes (`tools/differential/determinism.py`). | unset | jaic |
| `JAILINT_LIFETIME_MEMORY` | With the lifetime_memory example and one worker, measure selected lifetime facts separately from all other lint facts after each compiler finishes linting. | No destructive retained-fact profiling. | jailint, tests |
| `JAILINT_LIFETIME_STATS` | Print per-file body, CFG, candidate and rejection counts for the lifetime rules. | No lifetime coverage counters. | jailint |
| `JAILSP_REGIONS` | Set to `off` to make the language server allocate each compile from the system allocator instead of its own region, to compare memory use. | on (Unix only) | jailsp |
| `JAI_BASE_URL` | Where the installers fetch `v<version>/SHA256SUMS` and the archive from, for a mirror or a `file://` folder; it needs `JAI_VERSION`. | the repository's GitHub releases | installers |
| `JAI_BIN_DIR` | The folder `install.sh` puts its symlinks to the tools in. | `~/.local/bin` | installers |
| `JAI_INSTALL_DIR` | Where the installers unpack each version. | `~/.local/share/jai` (`install.sh`), `%LOCALAPPDATA%\Programs\jai` (`install.ps1`) | installers |
| `JAI_VERSION` | The release `install.sh` and `install.ps1` install, as `0.46.0` or `v0.46.0`. | unset: the latest release | installers |

#### Set by one tool for another

| Variable | Meaning | When unset | Read by |
| --- | --- | --- | --- |
| `JACKET_DEBUG_TEST_DIR` | A folder `jacket test` builds the one selected test into, and describes how to run it in, instead of running it. `jacket debug --test` sets it. | unset | jacket |
| `JACKET_DRIVER` | Set to `jacket` when `jacket` started this `jaic`, so the commands and options `jaic` suggests are the `jacket` ones a user can type. `jacket` sets it. | unset: jaic words its suggestions as `jaic` command lines | jaic |
| `JACKET_PROJECT` | The project name `jaic` shows in its header line; `jacket` sets it. | the main file's name | jaic |
| `JACKET_RUN_COMMAND` | The `jacket run -interp` command line, its words one per line. `jaic` takes `--bin` from it when a build file builds several programs, and repeats it in the choice it asks for. `jacket` sets it. | unset | jaic |
| `JACKET_SHARED_CASE` | The case a shared test program runs: `jacket test` builds a root's doc examples and golden programs as one program and sets it for each run. | unset | jacket |
| `JACKET_TOOLCHAIN` | Why this `jaic` is not the usual one (pinned by `jacket.toml`, chosen by an override); `jaic` shows it as a `toolchain` row under its header. `jacket` sets it. | unset | jaic |
| `JAIC_COVERAGE_DIR` | The directory a `-interp` run writes its line coverage to, one file per program. `jacket test --coverage` sets it. | the working directory | jaic |
| `JAIC_COVERAGE_FILE` | The file a `-interp` run writes its line coverage to. | unset: the file is named for the program, in `JAIC_COVERAGE_DIR` | jaic |
| `JAIC_DEBUG_ADDRESS_FILE` | A file `jaic -debug_compile_time` writes the address and one-time token of its debugger to, as JSON, once it listens. An editor reads it instead of scraping standard error. | unset | jaic |
| `JAIC_DEBUG_TYPES` | A folder `jaic` writes the type information of each executable to, for a debugger of the running program. `jacket debug` sets it. | unset | jaic |
| `JAIC_REPORT_EXE` | A file `jaic` appends the absolute path of each executable it writes to. `jacket run` and `jacket test` set it, because a metaprogram picks the name. A file that cannot be written fails the build. | unset | jaic |

#### Tests and fuzzing

| Variable | Meaning | When unset | Read by |
| --- | --- | --- | --- |
| `BUNDLETOOL_JAR` | The bundletool jar the Android tests validate the app bundle with (`tools/ci/install_android_sdk.py` installs it). | `bundletool/bundletool.jar` in `ANDROID_HOME`, else the Android tests that need it skip (fail with `JACKET_TEST_REQUIRE_TOOLS`) | tests |
| `CARGO_BUILD_TARGET` | Cargo's own. A test that builds a binary of the workspace reads it, to build it where the run that started the test built. | unset: cargo builds for the host | tests |
| `EXPECTED_PRELUDE` | The prelude the child process of the prelude-selection tests must find, or `missing`. | unset | tests |
| `JACKET_DATABASE_URL` | A PostgreSQL connection URL for the typed-query tests. | unset: the Postgres tests skip | tests |
| `JACKET_FORGE_API` | A base URL (`http://127.0.0.1:8080`) that replaces the API host of every forge `jacket dep` asks for release times. | each forge's own API host | jacket, tests |
| `JACKET_NEEDS` | The capabilities this machine has, as a comma-separated list (`gpu,audio_device,display`): added to `jacket test --needs`, over `[test] needs`, and given to every program `jacket test` runs, so a smoke program that finds a promised device missing fails instead of skipping (`needs_declared` in `Extensions/System`). | unset | jacket, tests |
| `JACKET_STDLIB_TARGETS_OS` | An operating system (`macos`): the stdlib-by-target check takes only its targets, as CI does on a Mac. | unset: every target | tests |
| `JACKET_STDLIB_TARGETS_PART` | `K/N`: the stdlib-by-target check takes every Nth module and target pair from the Kth, so CI can split it. | `1/1` | tests |
| `JACKET_TEST_BACKEND` | Starts every `jaic` the `jaic-cli` tests run with `-unoptimized_backend NAME`: NAME writes the unoptimized builds whose test names no `-backend`, and optimized ones stay with LLVM. `jaic` itself never reads it. The `direct-default` CI job sets `direct`. | unset: each build uses the backend `jaic` chooses | tests |
| `JACKET_TEST_BINDGEN` | A compiled `jaibindgen` (`tools/bindings/generator/jaibindgen.jai`) for the test that fetches, generates and compiles a recipe's library. | unset: the end-to-end recipe test is not run | tests |
| `JACKET_TEST_CHANGED` | A JSON list of changed paths for the CI test-selection helper (`tools/ci/select_tests.py`); narrows stdlib tests before partitioning. | unset: the full test catalogue | tests |
| `JACKET_TEST_CODEGEN_UNITS` | Runs the native build tests with the builds LLVM writes divided into N modules. | unset | tests |
| `JACKET_TEST_REQUIRE_DATABASE` | When set, a Postgres test fails instead of skipping when `JACKET_DATABASE_URL` is unset or empty. Only the CI job that starts a database sets it. | unset: a Postgres test without `JACKET_DATABASE_URL` skips | tests |
| `JACKET_TEST_REQUIRE_DEBUGGERS` | When set, the debugger visualizer tests fail instead of skipping when `lldb`, `gdb` or `cdb` is missing or cannot run a program. The CI legs that install the debuggers set it. | unset: a visualizer test whose debugger is missing skips | tests |
| `JACKET_TEST_REQUIRE_TOOLS` | When set, a Rust test whose external tool (a linker, `llvm-pdbutil`, a cross compiler) is missing fails instead of skipping. CI sets it. | unset: a test whose tool is missing skips | tests |
| `JACKET_TEST_RUNNER` | Set by `jacket test --runner`: the runner's words, one per line. A test that starts its own executable puts them before it. Not set for a runner whose words hold `{exe}` or `{args}`. | unset: programs start directly | jacket |
| `JACKET_TEST_TARGET_ARGS` | Set by `jacket test` for tests of another target: its `-os`, `-cpu` and `-target` options, one per line, name then value. A test that builds a program to start passes them to `jaic`. | unset: the tests run for the host | jacket |
| `JAIC_ABI_CLANG` | The `clang` the C ABI tests compare against. | `clang` | tests |
| `JAIC_ABI_CROSS` | Cross targets the C ABI tests also compile for, as a comma list of specs. | unset | tests |
| `JAIC_COMPILE_TIME_ENVIRONMENT_TEST` | A variable the compile-time environment test sets, to check that compile-time code of a 32-bit or big-endian target reads it. | unset | tests |
| `JAIC_CORPUS_ROOT` | The checkout whose `corpus/upstream` and `stdlib` the corpus sweep parses. | the repository | tests |
| `JAIC_CORPUS_STAGE` | How far the corpus sweep takes each file. | `parse` | tests |
| `JAIC_DIGEST_DIR` | The folder `ide_facts_golden::sweep` writes the editor-fact digests of the examples and compiler regressions to, to compare two builds. | unset: the sweep test refuses to run | tests |
| `JAIC_KEEP_TEST_TMP` | When set, test scratch directories are kept after the test. | unset: scratch directories are removed | tests |
| `JAIC_PRELUDE_TEST_CHILD` | Marks the child process of the prelude-selection tests, which run themselves again with `JAIC_PRELUDE` set. | unset | tests |
| `JAIC_REPLACE_BENCH` | A program's entry file; the ignored test `ide_facts_golden::replace_body_latency` times an editor check of it, then replacing each body of its folder in turn. | unset: the measurement skips | tests |
| `JAIC_TEST_BINARIES_BUILT` | Set by `tools/dev/dev.py test` when it runs the whole workspace, so that tests use the binaries that run built instead of replacing them while other tests start them. | unset: a test that needs a binary of the workspace builds it | tests |
| `JAIC_TEST_FONT_PATH` | A font file for stdlib tests that render text; without it they fail, unless they declare `optional(JAIC_TEST_FONT_PATH)`, which skips them. | unset | jacket |
| `JAIC_TEST_LIBRARY_MARKER` | A file the native-link test's library writes to, to show it was loaded. | unset | tests |
| `JAIC_TEST_STOP_WITH_PARENT_HELPER` | Makes a `jaic-toolchain` test run as the program that starts a child and is then killed. | unset | tests |
| `JAIC_TEST_TMPDIR` | Where test scratch directories are made. | the system temporary directory | tests |
| `JAIC_WASM_TEST` | A value the WebAssembly test passes to the program, which prints it back. | unset | tests |
| `JAILSP_ENFORCE_SCALE_BUDGET` | `1`: the language server scale test fails, instead of skipping, when its upstream corpus is not fetched. | unset: a missing corpus skips the test | tests |
| `JAILSP_SCALE_SANDBOX_INPUTS` | Rejected obsolete upstream scale input selector; it never grants permission to run outside the bench sandbox. | unset | tests |
| `JAI_DIFF_SEED` | Run the language server differential test with only this seed. | unset | tests |
| `JAI_DIFF_SEEDS` | How many seeds the language server differential test runs. | 2 | tests |
| `JAI_DIFF_STEPS` | How many random edits each seed of the language server differential test makes. | 6 | tests |
| `JAI_FUZZ_VERBOSE` | When set, the fuzz harness prints each input it checks. | unset | fuzzing |
| `JAI_IDE_AUDIT_REVISION` | Read at build time: the revision the language server coverage audit stamps into its report. | unset | tests |
| `JAI_UI_REPORT` | A file a program built with `Extensions/UI` writes its clickable and focusable widgets to, each time it settles; `tools/gui_smoke` reads it. | unset: no report | UI programs |
| `TYPING_FUZZ_DUMP` | A directory the typing-session rig writes the failing document to. | unset | tests |

#### Standard variables

| Variable | Meaning | When unset | Read by |
| --- | --- | --- | --- |
| `ANSICON` | Set by ANSICON; marks a Windows console that takes ANSI control codes. | unset | jaic, jacket |
| `CC` | The C compiler the native tests build their helper libraries with. | `cc` | tests |
| `CI` | Set by CI services: the build status lines are plain, no update notice is shown, and a missing test tool fails instead of skipping. | unset | jaic, jacket, jailsp, tests |
| `CLICOLOR_FORCE` | The same as `FORCE_COLOR`. | unset | jaic, jailint |
| `CMAKE_GENERATOR` | The build system CMake writes, for a library `jacket dep sync` builds with it. | CMake's own choice | jacket |
| `COLUMNS` | The width the live status line is fitted to. | the terminal's width | jaic |
| `ConEmuANSI` | `ON` marks a Windows console that takes ANSI control codes. | unset | jaic, jacket, jailint |
| `DEVELOPER_DIR` | The Xcode installation whose SDK and libclang jaic uses. | `xcode-select -p` | jaic |
| `FORCE_COLOR` | Anything but `0` turns colour on even when output is not a terminal. | unset | jaic, jailint |
| `GITHUB_ACTIONS` | Set by GitHub Actions: tests that need a capable filesystem stop skipping. | unset | jacket, tests |
| `GITHUB_TOKEN` | Sent with `jacket upgrade`'s release lookups, which raises GitHub's rate limit. | unset | jacket |
| `GITLAB_TOKEN` | Sent with `jacket dep`'s release lookups on gitlab.com, which raises its rate limit. | unset | jacket |
| `GIT_SSH` | Git's own choice of `ssh` program. `jacket dep` leaves SSH as it is when this or `GIT_SSH_COMMAND` is set. | unset | jacket |
| `GIT_SSH_COMMAND` | Git's own `ssh` command. When it is unset `jacket dep` runs `ssh -o BatchMode=yes` (or `core.sshCommand` with it), so a missing key fails instead of prompting. | unset | jacket |
| `HOME` | Locates the user cache when neither `JAIC_CACHE_DIR` nor `XDG_CACHE_HOME` is set. | unset | jaic, jacket |
| `INSTA_UPDATE` | `always` rewrites the test snapshots instead of failing on a difference. | unset | tests |
| `LANG` | See `LC_ALL`. | unset | jaic, jailint |
| `LC_ALL` | With `LC_CTYPE` and `LANG`: a UTF-8 locale selects the Unicode diagnostic layout. | unset | jaic, jailint |
| `LC_CTYPE` | See `LC_ALL`. | unset | jaic, jailint |
| `LIB` | On Windows, the library directories the MSVC linker searches; set by a developer prompt. | found from the Visual Studio and Windows SDK installs | jaic |
| `LIBRARY_PATH` | Extra library directories compile-time code may load native libraries from on Windows. | unset | jaic |
| `LLVM_PREFIX` | The LLVM install to use when the `llvm-sys` variable above is unset. CI sets both. A folder with no `bin/` is an error. | `llvm-config --prefix`, then Homebrew's `llvm@<major>` or `/usr/lib/llvm-<major>` | jaic, jacket |
| `LLVM_SYS_231_PREFIX` | The LLVM install jaic is built against; its `bin/` supplies `clang`, `wasm-ld` and the LLVM tools. The name carries the LLVM version (`LLVM_SYS_<major><minor>_PREFIX`). A folder with no `bin/` is an error. | unset | jaic, jacket |
| `LOCALAPPDATA` | The Windows user cache root; jacket caches its compiled documentation theme here. | unset | jacket |
| `MACOSX_DEPLOYMENT_TARGET` | The macOS version native output targets, and the minimum version jaic passes `ld`. `jacket` builds recipes for it. | the SDK's | jaic, jacket |
| `NO_COLOR` | Any value turns colour off. | unset | jaic, jacket, jailint |
| `PATH` | Where tools such as the linker, `clang` and `wasm-ld` are searched for. | the process's | jaic, jacket, jailsp, tests |
| `PATHEXT` | The executable extensions tried when a test looks a tool up on Windows. | the Windows default | tests |
| `ProgramFiles` | Where Visual Studio and the Windows SDK are looked for. | `C:\Program Files` | jaic |
| `ProgramFiles(x86)` | See `ProgramFiles`. | `C:\Program Files (x86)` | jaic |
| `RUST_BACKTRACE` | When set, an internal compiler error shows the Rust backtrace. | unset | jaic |
| `SDKROOT` | The macOS SDK native output links against, in place of the selected Xcode's. | unset | jaic |
| `SystemRoot` | The Windows folder, whose `System32\tar.exe` `jacket upgrade` runs. | unset: on Windows `jacket upgrade` fails and says to set it (Windows sets it for every program) | jacket |
| `TERM` | `dumb` turns colour, layout characters and the live status line off. | unset | jaic, jacket, jailint |
| `WT_SESSION` | Set by Windows Terminal; it gets the Unicode diagnostic layout. | unset | jaic, jailint |
| `XDG_CACHE_HOME` | The user cache root; `jaic` uses its `jaic` folder. | unset | jaic, jacket |

### Shell completions

`jacket completions` prints a completion script for `jacket`; with `--tool jaic` it prints the one for the flags of `jaic`, which `jaic -completions <shell>` prints too.

Print a shell completion script for jacket, or for the flags of `jaic`

```text
jacket completions [OPTIONS] <SHELL>
```

#### Arguments

| Argument | Meaning |
| --- | --- |
| `<SHELL>` | The shell to complete in: bash, zsh or fish |

#### Options

| Option | Meaning |
| --- | --- |
| `--tool <TOOL>` | Whose commands and flags to complete: `jacket`'s own, or `jaic`'s (which `build`, `check` and `run` take) [default: jacket] [possible values: jacket, jaic] |
| `-h, --help` | Print help |

### Installing

`jacket version` prints the version of `jacket` and every tool it fronts; `jacket upgrade` installs the latest release over this one.

#### jacket version

Print the version of jacket and of every tool it fronts

```text
jacket version
```

##### Options

| Option | Meaning |
| --- | --- |
| `-h, --help` | Print help |

#### jacket upgrade

Install the latest release over this installation

```text
jacket upgrade [OPTIONS]
```

##### Options

| Option | Meaning |
| --- | --- |
| `--version <TAG>` | Install this release (`0.22.0` or `v0.22.0`) instead of the latest |
| `--check` | Only report whether an update exists |
| `-y, --yes` | Do not ask for confirmation |
| `-h, --help` | Print help |
