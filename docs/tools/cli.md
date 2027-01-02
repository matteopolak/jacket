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

The [reference](../reference/tools.md#compiling) describes each one. These need more than a table row.

`-check` and `-interp` cannot be combined, and each accepts and ignores build-only options such as `-exe`, `-o` and `-sanitize`, so one command line can build, check or interpret. A build flavour (`-od`, `-o`, `-very_debug`) overrides the optimization level a build program sets, so do not combine it with `-O0` to `-O3`.

Unoptimized builds use `direct`, jaic's own code generator, which targets the baseline CPU and falls back to LLVM for what it cannot build. `-backend llvm` uses LLVM for those too, and `-backend direct` fails instead of falling back. With debug information, only library procedures are inlined, so you can step into yours.

`-deps` and `-deps_file` list the files a compile read: its sources and the files compile-time code opened or looked for. `-emit_references FILE`, with `-check`, writes one JSON line for each use of a standard library declaration in your own files:

```json
{"module":"Basic","name":"print","kind":"procedure","declared":{"file":"Basic/module.jai","line":120},"used":{"file":"/src/main.jai","line":4,"column":5}}
```

`-cache DIR` keeps what the compiler learns about the library between runs ([module cache](output-folder.md#the-module-cache)). `-profile`, `-profile_ops` and `-coverage`, with `-interp`, count what the interpreter runs. The `-dev_*` options are for working on the compiler and may change at any time.

### Where the executable goes

It is named after the source file and sits beside it, with `.exe` on Windows. `-exe app` renames it (`-exe bin/app.out` keeps your extension), a relative `-exe` path is read from where you ran `jaic`, and `-output_path out/` sets the folder a relative one goes in. `-intermediate_path DIR` keeps object files in `DIR`. jaic refuses to write over a source file it read. [`jacket build`](output-folder.md) puts all of these in the project's output folder.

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
❯ hello  aarch64-apple-darwin · jaic 0.48.1
  build.jai                 16 ms   22%  build script
    compile                7.6 ms   11%
    run                    8.5 ms   12%
  hello                     56 ms   78%
    parse                  0.8 ms    1%
    type check              34 ms   46%
    codegen                5.2 ms    7%  direct · 10 threads
    link                    17 ms   23%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.05 s
```

The header has the project's name, the target and the jaic version. Each phase row gives its time and share of the build, and `codegen` and `link` name the backend and linker. A `toolchain` row under the header means this `jaic` is unusual, such as one reading a standard library from `JAIC_STDLIB`. The verdict line counts warnings or says where a failure stopped, and diagnostics print after it.

On a terminal the last line shows what the compiler is doing. When standard error is not a terminal, or with `-quiet`, none of this is printed. `NO_COLOR`, `-no_color`, `-msvc_format`, `TERM=dumb` and `CI` drop the live line, and `JAIC_PROGRESS=off|plain|live` forces a mode. Colour is off with `NO_COLOR` or `-no_color` and through a pipe unless `FORCE_COLOR` or `CLICOLOR_FORCE` is set. `-msvc_format` prints each diagnostic as `path(line,col): error: message` for IDEs.

### Timings

The rows do not overlap. `front end` is parsing, type checking and lowering, and `compile-time code` is the time `#run`s and build programs took. When a build program creates workspaces, rows are grouped by what was built, and the build program's own group shows `compile`, `run` and `programs run`, the time it waited on programs it started (Linux and macOS).

`-timings_raw` prints the same measurements as `jaic-` prefixed lines for tools, in place of the rows.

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
