# The `jaic` command line

`jaic` is the compiler. It has no subcommands: you give it a `.jai` file and it builds a native executable next to it, pulling in other files through `#load` and `#import`.

```sh
jaic main.jai                  # build ./main (main.exe on Windows)
jaic main.jai -check           # only type-check; write nothing
jaic main.jai -interp          # run main in the interpreter, no executable
jaic main.jai -interp -- a b   # ...passing arguments to the program
jaic main.jai -o               # optimized build
jaic main.jai -os windows -cpu arm64
```

Options can go before or after the file. `jaic -help` lists them all, as does the [command-line reference](../reference/tools.md#compiling). For a project, [`jacket`](jacket.md) runs `jaic` with your arguments plus the entry file and settings from `jacket.toml`.

## Options

The reference describes each option. This is what its table doesn't say.

`-check` and `-interp` can't be combined, and either one accepts and ignores build-only options such as `-exe`, `-o` and `-sanitize`, so one command line can build, check or interpret. A build flavour (`-od`, `-o`, `-very_debug`) overrides the optimization level a build metaprogram sets, so don't combine it with `-O0` to `-O3`.

Cranelift writes unoptimized builds, `direct` those for wasm, and each hands LLVM what it cannot build. `-backend llvm` uses LLVM for unoptimized builds too (Cranelift backend). `-backend direct` uses jaic's own code generator, written here: about half the compiler instructions of Cranelift for an unoptimized build, baseline CPU only (`-cpu` and target features are refused), except that a `#target_features` procedure gets AVX2 vector instructions on x86-64 (`"avx2"`) and `simd128` ones on wasm (`"simd128"`); arm64 builds use NEON everywhere, and it fails, naming the construct, on what it cannot write; with `-unoptimized_backend direct`, llvm writes such a build instead ([what it leaves to LLVM](build-profiles.md#what-direct-leaves-to-llvm)). It inlines a procedure whose body is straight-line code where the procedure or the call says `inline`, unless the call says `no_inline`. With debug information it inlines only the library's procedures, so that yours can be stepped into.

`-deps` and `-deps_file` list the files a compile read: its sources, and the files that compile-time code opened for reading. A file that code looked for and did not find is listed, and one the compile wrote first is not. What a program or library that the code runs opens is not seen. CI uses `-deps` to choose jobs, and `jacket test` records what its own compiles read with `-deps_file` ([jacket test](jacket-test.md#dependency-store)). `-deps_file` writes the whole file or nothing, so a failed compile leaves none.

`-emit_references <file>` (with `-check`) lists the standard library declarations your program's own files use, as resolved by the compile, one JSON line per use: `module`, `name` (`Owner.member` for a field or enum value), `kind`, `declared` (`file` relative to the library, `line`) and `used` (`file`, `line`, `column`). An overloaded call or operator names the overload that was chosen, and a direct call also has `passed`, the parameters it gave arguments for, the rest having taken their defaults. It too is written whole or not at all. Example: `{"module":"Basic","name":"print","kind":"procedure","declared":{"file":"Basic/module.jai","line":120},"used":{"file":"/src/main.jai","line":4,"column":5}}`.

`-profile`, `-profile_ops` and `-coverage` (with `-interp`) count what the interpreter runs, and the `-dev_*` flags are for studying the compiler and may change at any time.

### Where the executable goes

It's named after the source file and sits beside it, with `.exe` on Windows even when the name has a dot (`21.3_check.exe`). `-exe app` renames it, keeping any extension you write (`-exe bin/app.out`), a relative path such as `-exe build/app` is taken from where you ran `jaic`, and `-output_path out/` sets the folder a relative `-exe` goes in. While a build links, its object files are in a folder of its own beside the executable, removed afterwards, so two builds into one folder don't collide. `-intermediate_path DIR` puts that folder in `DIR`; an unoptimized macOS build keeps its objects in `.build/`, or in `DIR`. jaic refuses to write the executable, or the file of `-emit_ir`, `-deps_file` or `-emit_references`, over a source file the compile read. All of this is for the main workspace only, and `jacket build` points both folders at the project's [output folder](output-folder.md).

### Arguments for plugins, metaprograms and programs

```sh
jaic build.jai +Check - release -- arg1 arg2
#              ^^^^^^ ^^^^^^^^^ ^^^^^^^^^^^^
#              plugin   meta-     program
#                      program   (with -interp)
```

`+Name` loads a plugin, and what follows it, up to the next `+Name`, `-` or `--`, is its options. Module parameters are part of the name, as in `'+Check(CHECK_BINDINGS=false)'`. A lone `-` starts the metaprogram's arguments (`compiler_get_command_line`), and `--` the program's, which only makes sense with `-interp` and is an error without it.

## Output

`jaic` prints a header, a row for each phase as it finishes and a verdict:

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

The header has the project's name, the target and the jaic version. A `toolchain` row appears under it only when this `jaic` is unusual: a different version from the jacket that started it, reading its standard library from the source tree it was built from (`stdlib from checkout`) or from a `JAIC_STDLIB` elsewhere (`custom stdlib (JAIC_STDLIB)`), or a development build.

Each phase row gives its time and share of the build, and `codegen` and `link` name the backend and linker (`cranelift`, `lld 21.1.8 via clang`, `ld 1167.5 (Apple) via cc 21.0.0`, `mold`, `link.exe`), the linker being whichever the link's flags select. A phase under 0.5 ms, or one that didn't run, is left out. A terminal shows the rows as they happen and adds the shares when the build ends.

The verdict is `✓ built debug [unoptimized] in 0.76 s`, `✓ checked in 0.3 s` or `✓ compiled in 0.3 s` (`-interp`), and `built optimized` whenever the output was, even if only a build file asked. Warnings are counted after it, a failure says where it stopped (`× failed in front end after 0.11 s  1 error · 1 warning`) and diagnostics print after the verdict, never between rows.

On a terminal the last line is live: a spinner, what the compiler is doing (`parsing 38 files`, `checking 5,120 procedures`, `linking`), the seconds so far and any warning count. It appears after 150 ms, so a quick build never shows it, and it moves out of the way for anything else that prints. While it's up, compile-time code and the programs it starts write to pseudo-terminals that jaic copies to the real one, so they keep their colours and window size. On Windows they write to a pipe, so a program that asks finds no console, prints without colour and can't read the window size. The glyphs are `❯ ✓ × ·` in Unicode and `> + x .` otherwise, following `JAIC_DIAGNOSTICS`, the locale or Windows Terminal, and colour is off with `NO_COLOR` or `-no_color`, and through a pipe unless `FORCE_COLOR` or `CLICOLOR_FORCE` asks for it.

When standard error isn't a terminal, or with `-quiet`, none of this is printed, though `-verbose` still prints its `backend` and `linker` rows. `NO_COLOR`, `-no_color`, `-msvc_format`, `TERM=dumb` or `CI` drop the live line and keep the rest, and `JAIC_PROGRESS=off|plain|live` forces a mode. Plain output is coloured when diagnostics would be: on a terminal under `CI`, or anywhere with `FORCE_COLOR` or `CLICOLOR_FORCE` set, unless `NO_COLOR` or `-no_color` is set. `-msvc_format` also prints each diagnostic as `path(line,col): error: message` for IDEs.

### Timings

The rows don't overlap, so their shares add to 100%. `front end` is parsing, semantic analysis and lowering to IR, and `compile-time code` is the time `#run`s and metaprograms took, which happens during analysis and is subtracted from the front end.

When a build program creates workspaces, the rows are grouped by what was built, each group showing its total with its parts under it. The build program's group, tagged `build script`, has `compile` (up to the first compile-time code), `run` (its own running, apart from programs it waited for) and `programs run` (time waiting on programs it started with `run_command`, `create_process` or `system`, naming the slowest and counting the rest; overlapping programs count once, and time inside a workspace's compile belongs to the workspace). Each workspace's group has `parse`, `type check` and `compile-time code`, and the one that wrote the output also `prepare output`, `codegen`, `link` and `debug info`. Time that no row accounts for shows as `unaccounted` once it's at least 20 ms and 3% of the build.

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

A `#run` that starts programs in a build without workspaces gets a `programs run` row too. Programs are timed on Linux and macOS, not Windows. `prepare output` finishes the IR for the backend, `load backend` opens the code generator's library in a `lazy-llvm` build, `codegen` writes objects (with dim rows for `lower`, `optimize`, `emit` and `unit`, which split its wall time in proportion to CPU time), `link` runs the linker and `debug info` collects macOS debug information.

`-timings_raw` prints the same measurements for tools, in place of the rows: `jaic-timing: <phase> <seconds> <calls>` per phase, and for a build that writes native code `jaic-codegen-input: <functions> <instructions>`, the size of the IR handed to the code generator, and one `jaic-codegen-stage: <stage> <span> <summed> <calls>` line per stage of code generation: `lower` builds the backend's IR (an LLVM module, or Cranelift functions), `optimize` runs LLVM's passes, `emit` is the backend's own step to an object (LLVM's code generator, `direct`'s lowering, or Cranelift's compiler and object writer), and `unit` is the rest of each unit (module setup and teardown, verifying, writing files). Units run in parallel, so `span` is the seconds from the first unit entering the stage to the last leaving it, and `summed` adds up every unit's time in it. It also prints `jaic-alloc:` lines for Rust allocations: one per phase, and `bodies` for what lowering procedure bodies took of the front end. `jaic-stat: <name> <count>` lines count repeated front-end work, the same on every run: `pending-expansions` (times a top-level `#if` or generated declaration was expanded, retries included) and `type-table-passes` (times the compile-time type table was rebuilt), `struct-layouts` (struct layouts begun, a failed one asked for again counted again) `struct-layout-failures`, and `plain-if-checks` (times a waiting conditional was tested for being a plain `#if` to decide ahead of ordinary expansion), `overload-candidates` (procedures matched against a call's arguments, accepted or not), `pending-items-passed` (finished top-level items that expanding a scope's pending items went over, counted each time), `file-path-copies` (source file paths copied into the program's file table), `host-twins-built` (host twins a cross build made; one), `suppression-tables` (files lexed and parsed to read the suppression comments that apply to a warning), `lexed-bytes` (bytes of source text lexed whole; lints add none, as they read the compile's own lexing), `message-records` (syntax nodes and other records of the compiler's messages built for a build program), and `literal-table-elements` (elements of integer literal tables written as bytes without being checked one by one). A build with the Cranelift backend (the default without `-O`) or `direct` adds up to five `jaic-slow-function: <seconds> <instructions> <name>` lines: the functions that took longest to compile. One huge generated function, whose register allocation grows faster than its size, shows up there.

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

With `-interp`, a program that runs to the end exits with its own status ([diagnostics](diagnostics.md#exit-status)).

Environment variables and [shell completions](../reference/tools.md#shell-completions) are in the [reference](../reference/tools.md#environment-variables). See also [metaprogram plugins](../spec/compile-time/workspaces.md), [build options](../spec/modules/build-system.md) and [diagnostics](diagnostics.md).
