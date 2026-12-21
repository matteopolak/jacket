# The `jaic` command line

`jaic` is the compiler. It has no subcommands. Give it a `.jai` file and it builds a native executable next to it.

```sh
jaic main.jai                  # build ./main (main.exe on Windows)
jaic main.jai -check           # only type-check; write nothing
jaic main.jai -interp          # run main in the interpreter, no executable
jaic main.jai -interp -- a b   # ...passing arguments to the program
jaic main.jai -o               # optimized build
jaic main.jai -os windows -cpu arm64
```

Options go before or after the file. `jaic -help` lists every option, and the [command-line reference](../reference/tools.md#compiling) has the full table. [`jacket`](jacket.md) runs `jaic` with your arguments plus the project's entry file and settings. Other source files come in through `#load` and `#import`.

## Options

Every option is in the [reference](../reference/tools.md#compiling). These behaviours are not in the table:

- `-check` and `-interp` can't be combined. With either one, build-only options (`-exe`, `-o`, `-sanitize`, ...) are accepted and ignored, so one command line can build, check or interpret.
- `-deps` and `-deps_file` list the source files a compile read. CI uses `-deps` to pick jobs (CI job selection). `jacket test` records the lists its own compiles read with `-deps_file` ([jacket test](jacket-test.md#dependency-store)). `-deps_file` writes the file whole or not at all, so a failed compile writes none.
- `-emit_references <file>` (with `-check`) lists the standard library declarations the program's own files use, from what the compile resolved: one JSON line per use with `module`, `name` (`Owner.member` for a field or enum value), `kind`, `declared` (`file` relative to the library, `line`) and `used` (`file`, `line`, `column`). An overloaded call names the overload it chose, and an operator (binary, unary or index) names the overload it ran. A direct call of a procedure also has `passed`, the parameters it gave an argument for; the rest took their defaults. Like `-deps_file`, the file is written whole or not at all. Example: `{"module":"Basic","name":"print","kind":"procedure","declared":{"file":"Basic/module.jai","line":120},"used":{"file":"/src/main.jai","line":4,"column":5}}`.
- `-profile`, `-profile_ops` and `-coverage` (with `-interp`) count what the interpreter runs (coverage).
- `-dev_*` flags study the compiler itself and may change at any time.
- A build flavor (`-od`, `-o`, `-very_debug`) overrides a build metaprogram's optimization level. Don't combine it with `-O0` to `-O3`.
- Cranelift writes unoptimized builds and hands LLVM what it cannot build. `-backend llvm` uses LLVM for unoptimized builds too (Cranelift backend). `-backend tpde` has TPDE compile jaic's IR to an unoptimized x86-64 Linux build and fails on anything it cannot write (TPDE backend). `-backend direct` uses jaic's own code generator, written here: about half the compiler instructions of Cranelift for an unoptimized build, baseline CPU only (`-cpu` and target features are refused), and like TPDE it fails, naming the construct, on what it cannot write; with `-unoptimized_backend direct`, llvm writes such a build instead (direct backend).

### Where the executable goes

- The executable is named after the source file and sits next to it. On Windows it gets `.exe`, also for a name with a dot, as in `21.3_check.exe`.
- `-exe app` changes the name. An extension written there is kept: `-exe bin/app.out`.
- `-exe build/app` is relative to where you ran `jaic`.
- `-output_path out/` sets the directory a relative `-exe` goes in.
- Object files go beside the executable. An unoptimized macOS build keeps them in `.build/` there. `-intermediate_path DIR` names another folder for them.

These settings affect only the main workspace. `jacket build` sets both folders to the project's [output folder](output-folder.md).

### Arguments for plugins, metaprograms and programs

```sh
jaic build.jai +Check - release -- arg1 arg2
#              ^^^^^^ ^^^^^^^^^ ^^^^^^^^^^^^
#              plugin   meta-     program
#                      program   (with -interp)
```

- `+Name` loads the plugin `Name`. What follows, up to the next `+Name`, `-` or `--`, is its options. Module parameters go in the name: `'+Check(CHECK_BINDINGS=false)'`.
- A lone `-` starts the metaprogram's arguments (`compiler_get_command_line`).
- `--` starts the program's arguments. Only `-interp` runs the program, so `--` without `-interp` is an error.

## Output

`jaic` prints a header, a row for each phase as it finishes, and a verdict:

```console cwd=../examples/readme/hello cache
$ jacket build
❯ hello  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 16 ms   22%  build script
    compile                7.6 ms   11%
    run                    8.5 ms   12%
  hello                     56 ms   78%
    parse                  0.8 ms    1%
    type check              34 ms   46%
    codegen                5.2 ms    7%  cranelift 0.134.4 · 10 threads
    link                    17 ms   23%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.05 s
```

- The header is the project's name, the target and the jaic version. A `toolchain` row follows it only when this `jaic` is unusual: it differs from the jacket that started it, reads its standard library from the source tree it was built from (`stdlib from checkout`) or from a `JAIC_STDLIB` that names another folder (`custom stdlib (JAIC_STDLIB)`), or is a development build. An installed release, whose library sits beside it, shows no row.
- Each phase row has its time, its share of the build and, for `codegen` and `link`, the backend and the linker that runs (`ld 1167.5 (Apple) via cc 21.0.0`, `lld 21.1.8 via clang`, `GNU ld 2.38 via cc`, `mold`, `gold`, `link.exe`); the linker is the one the link's own flags select (`-fuse-ld=lld` is `lld`), and a driver is asked once per set of those flags, with the answer kept beside the toolchains. A link that runs Apple's `ld` without the driver says `ld 27106.1 (Apple)` with no `via`. A phase under 0.5 ms and a phase that did not run (a check has only the front end) are left out. The shares add up to 100%. They show once the build ends: a terminal first shows each row without its share, then redraws the rows with it.
- The verdict is `✓ built debug [unoptimized] in 0.76 s`, `✓ checked in 0.3 s` or `✓ compiled in 0.3 s` (`-interp`), `✓ built optimized in 0.76 s` when the output written was optimized, whatever the command line asked for (a build file sets the options of the workspaces it creates), with a yellow `1 warning` after it when there were any. A failed build says where it stopped: `× failed in front end after 0.11 s  1 error · 1 warning`.
- Diagnostics print after the verdict, never between status lines.
- On a terminal, the last line is a live line redrawn in place: a spinner, what the compiler is doing (`parsing 38 files`, `checking 5,120 procedures`, `generating code`, `linking`), the seconds so far and, once there are any, `N warnings`. It appears after 150 ms, so a fast build never shows it. Rows, diagnostics and program output erase it first. While the line is shown on a terminal, standard output and error of compile-time code (and of every program it starts) are pseudo-terminals that jaic copies to the real terminal, so they still see a terminal and keep their colours and the window size. Whatever they print, by any means, takes the line down and it comes back once output has stopped for a moment; compile-time code that prints nothing leaves it up. On Windows the output goes through a pipe that jaic copies the same way, for the handles and for the C runtime's descriptors 1 and 2; the line comes down for what they print and returns after it, but a program that asks finds no console, so it prints no colours and cannot read the window size. jaic turns on escape-code processing for the console when it draws the line.
- The glyphs follow the diagnostics renderer's choice (`JAIC_DIAGNOSTICS`, a UTF-8 locale or Windows Terminal): `❯ ✓ × ·` in Unicode, `> + x .` otherwise. Colour is off with `NO_COLOR`, `-no_color` or a pipe.

When to print:

- When stderr is not a terminal, or with `-quiet`, nothing is printed. `-verbose` still prints its `backend` and `linker` rows in any mode.
- `NO_COLOR`, `-no_color`, `-msvc_format`, `TERM=dumb` or `CI` print the header, rows and verdict without the live line.
- `JAIC_PROGRESS=off|plain|live` forces a mode.
- Plain output is coloured when diagnostics would be: on a terminal under `CI`, or anywhere with `FORCE_COLOR` or `CLICOLOR_FORCE` set, unless `NO_COLOR` or `-no_color` is set.

`-msvc_format` prints one `path(line,col): error: message` per diagnostic for IDEs.

### Timings

The rows do not overlap, so the shares add up to 100%:

- `front end` is parsing, semantic analysis and lowering to IR. `compile-time code` is the time `#run` and metaprograms spent running. It happens in the middle of semantic analysis, so its time is taken out of the front end, not added.
- When a build program (`build.jai`) creates workspaces, the rows are grouped by what was built. Each group is a row with its total and, under it, its parts. The build program's group is named for its file and tagged `build script`:
  - `compile` is the time before compile-time code first ran: parsing and checking the build program.
  - `run` is the build program running itself, apart from the programs it waited for.
  - `programs run` is the time spent waiting for programs the build program started (`run_command`, `create_process`, `system`), from the start of each program to the moment the build program collected it. The note names the slowest program and counts the other runs: `hdiutil (5.50 s) · 3 more`. Programs running at the same time count once, and time inside a workspace's compile belongs to the workspace. The row is left out when no program ran.

  Each workspace it creates is a group named for the workspace, with `parse`, `type check` and `compile-time code`, and, for the workspace that wrote the output (the last one stepped), `prepare output`, `codegen`, `link` and `debug info`. A time that no row accounts for is the `unaccounted` row, shown when it is at least 20 ms and 3% of the build. The shares are of the whole build.

  ```text
    first.jai               0.30 s    3%  build script
      compile               11 ms   <1%
      run                  276 ms    3%
      programs run         5.60 s   57%  hdiutil (5.50 s) · 3 more
    focus                  3.70 s   37%
      parse                 18 ms   <1%
      type check           473 ms    5%
      compile-time code    241 ms    2%
      codegen              2.71 s   28%  llvm 23.1 · 10 threads
      link                 138 ms    1%  ld 1167.5 (Apple) via cc 21.0.0
      debug info           131 ms    1%
  ```
  A `#run` that starts programs in a build without workspaces gets the same `programs run` row, taken out of its `compile-time code`. Programs are timed on Linux and macOS; a Windows build shows none.
- `prepare output` finishes the IR for the backend, `load backend` opens the code generator's library (a `lazy-llvm` build), and `codegen` writes the objects. Under `codegen`, dim rows give each stage (`lower`, `optimize`, `emit`, `unit`) its share of the summed CPU time, applied to `codegen`'s wall time, so they add up to the `codegen` row.
- `link` runs the linker and `debug info` collects macOS debug information.

`-timings_raw` prints the same measurements for tools, in place of the rows: `jaic-timing: <phase> <seconds> <calls>` per phase, and for a build that writes native code `jaic-codegen-input: <functions> <instructions>`, the size of the IR handed to the code generator, and one `jaic-codegen-stage: <stage> <span> <summed> <calls>` line per stage of code generation: `lower` builds the backend's IR (an LLVM module, or Cranelift functions), `optimize` runs LLVM's passes, `emit` is the backend's own step to an object (LLVM's code generator, TPDE, or Cranelift's compiler and object writer), and `unit` is the rest of each unit (module setup and teardown, verifying, writing files). Units run in parallel, so `span` is the seconds from the first unit entering the stage to the last leaving it, and `summed` adds up every unit's time in it. It also prints `jaic-alloc:` lines for Rust allocations: one per phase, and `bodies` for what lowering procedure bodies took of the front end. `jaic-stat: <name> <count>` lines count repeated front-end work, the same on every run: `pending-expansions` (times a top-level `#if` or generated declaration was expanded, retries included) and `type-table-passes` (times the compile-time type table was rebuilt), `struct-layouts` (struct layouts begun, a failed one asked for again counted again) `struct-layout-failures`, and `plain-if-checks` (times a waiting conditional was tested for being a plain `#if` to decide ahead of ordinary expansion), `overload-candidates` (procedures matched against a call's arguments, accepted or not), `pending-items-passed` (finished top-level items that expanding a scope's pending items went over, counted each time), `file-path-copies` (source file paths copied into the program's file table), `host-twins-built` (host twins a cross build made; one), `suppression-tables` (files lexed and parsed to read the suppression comments that apply to a warning), `lexed-bytes` (bytes of source text lexed whole; lints add none, as they read the compile's own lexing), `message-records` (syntax nodes and other records of the compiler's messages built for a build program), and `literal-table-elements` (elements of integer literal tables written as bytes without being checked one by one). A build with the Cranelift backend (the default without `-O`) adds up to five `jaic-slow-function: <seconds> <instructions> <name>` lines: the functions that took longest to compile. One huge generated function, whose register allocation grows faster than its size, shows up there.

### Exit status

| Status | Meaning |
| --- | --- |
| 0 | success |
| 1 | the program didn't compile, a file couldn't be read, or a runtime error stopped it |
| 2 | a mistake on the command line |
| 3 | a build found no `main` |
| 101 | an internal compiler error (please report it) |
| 120 | `JAIC_MEMORY_LIMIT` reached |
| 121 | native code crashed under the interpreter |

With `-interp`, a program that runs to the end exits with its own status. See [diagnostics](diagnostics.md#exit-status).

## Environment variables and completions

Environment variables are in the [reference](../reference/tools.md#environment-variables). Completion scripts are in its [shell completions](../reference/tools.md#shell-completions) section. See also [metaprogram plugins](../spec/compile-time/workspaces.md), [build options](../spec/modules/build-system.md) and the [diagnostics](diagnostics.md) renderer.
