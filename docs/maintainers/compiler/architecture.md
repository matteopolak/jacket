# Compiler architecture

Jacket is one compiler library, `jaic`, with code generators under it and tools on top. The interpreter, both native backends, the language server and the linter all work from the same front end, so a rule of the language is implemented once.

## From source to program

```text
source -> lexer -> parser -> checking (sema) -> IR -+-> interpreter
                                                    +-> direct ---+-> objects -> linker
                                                    +-> LLVM -----+
```

The front end reads files and parses them into a syntax tree. Keywords are ordinary identifiers that the parser reads by position, and the parser stops at the first error. Parts of the standard library are parsed only when something uses them.

Checking is demand-driven: a declaration is entered into its scope first and resolved the first time something needs its type, layout or value, with cycles detected. This is what lets compile-time code and declarations depend on each other in any order. Checking produces the typed program and lowers procedures to IR, and anything unsupported must end in a diagnostic, never in code that silently does something else.

Compile-time code is part of checking. A `#run`, a constant that needs evaluation or a `#modify` is lowered like any procedure and executed by the interpreter, then checking continues with the result. A build program is compile-time code too: it creates workspaces, sets options and reads the compiler's messages.

Once the program is checked, IR goes to a backend and the objects are linked with the system's tools. Targets, output types and linker arguments are settings of the build, made on the command line or by the build program.

## Why an interpreter and two backends

- The interpreter runs compile-time code on the compiling machine, whatever the target is. The same engine runs `jaic -interp` and the browser playground, where there is nothing to link.
- The `direct` backend is Jacket's own, and turns IR into machine code in one pass without a code generator library. It is the default for unoptimized builds of x86-64, arm64 and WebAssembly, where compile speed matters most. When it was only chosen by default and meets something it can't compile, the whole build goes to LLVM; when you ask for it, it reports the construct.
- The LLVM backend does optimized builds, sanitizers and the targets and CPU features `direct` doesn't cover. A released `jaic` loads it as a shared library on the first build that needs it, so other commands don't pay for it.

Both backends read the same IR, so a difference in a program's behaviour between the three is a bug, and [differential testing](../tools/testing.md#differential-testing) looks for them.

## Crates

All are under `crates/`.

| Crate | Part |
| --- | --- |
| **Front end** | |
| `jaic-syntax` | Sources, diagnostics, lexer, parser and syntax tree, with no type checking |
| `jaic` | Checking, IR, interpreter, build API, editor facts and the target model |
| `jaic-cli-args`, `argdef`, `argdef-derive` | The compiler's options, shared with `jacket`, declared as structs |
| `jaic-isa` | The instruction tables behind `#asm` |
| `jaic-codec`, `jaic-codec-derive` | Binary encoding of what the module cache stores |
| `structeq`, `structeq-derive` | Structural equality that ignores identities |
| **Backends** | |
| `jaic-direct` | The one-pass code generator |
| `jaic-asm` | Its machine-code buffers and instruction emitters |
| `jaic-object`, `jaic-dwarf`, `jaic-codeview` | Its object files and debug information |
| `jaic-llvm` | LLVM code generation |
| `jaic-backend` | `jaic-llvm` as the shared library a release opens |
| `jaic-windows-check` | Stops a Windows LLVM build without the static C runtime |
| **Linking** | |
| `jaic-native` | Build options, link commands and the backend loader |
| `jaic-toolchain` | Finds linkers, sysroots and runners, and says how to get a missing one |
| **Tools** | |
| `jaic-cli` | The `jaic` command |
| `jacket` | The `jacket` command: builds, tests, dependencies, documentation and running the other tools |
| `jailint` | The linter |
| `jai-language-server` | The language server |
| `jaic-debug` | Debugger server for compile-time code |
| `jai-wasm` | The compiler and language server in the browser |
| **Support** | |
| `jacket-config` | `jacket.toml`, the environment variables and LLVM discovery |
| `jacket-output` | The `target/` folder, its locks and size limit |
| `test-support` | Shared test helpers |

Only the syntax layer is separate from `jaic`: checking, the interpreter and the build API call each other both ways. The standard library in `stdlib/` is plain Jai that the compiler reads like any program, from disk or from memory.

## Threads

Checking is single-threaded. Worker threads parse files ahead of it, code generation runs a thread per unit, and one shared pool serves those jobs and `jailint`. Because of the parse workers, internal numbers such as symbol and syntax node ids vary between runs. Nothing visible may depend on them: sort by spelling, and check with `tools/differential/determinism.py --scramble`.

## The module cache

A compile spends much of its time on standard library code that did not change, so `jaic` can keep results between compiles: the declarations of library modules, lowered procedure bodies, the answers of compile-time code and compiled functions. The language server holds them in memory and shares them between its workers; `jaic -cache` and `jacket` keep them on disk in the output folder.

A cached compile must give exactly what a compile without the cache gives, so anything doubtful is a miss. `-cache_stats` shows what was reused.

## Tools on the compiler

- **Language server.** `jailsp` has a syntax layer, which works even when the text doesn't parse, and a semantic layer, which compiles the open files with `jaic` and asks for editor facts: what each name refers to and each expression's type. Compile-time code runs sandboxed with a budget there. The browser build runs the same server inside WebAssembly.
- **Linter.** `jailint` runs its rules on the program `jaic` checked, so they know types and references. In code the compiler skipped, such as a branch an `#if` left out, rules read only the text. The language server reports the same lints.
- **Formatter.** `jaifmt` is a Jai program that `jaic` compiles when a release is built. The language server and `jacket` run it as a separate program.
- **Documentation.** `jaic -doc_model` describes libraries with the compiler's parser, and `jacket doc` turns that into a website, optionally with the browser compiler for runnable examples.

`jacket` is the front door and keeps the other tools as separate programs, which it finds next to itself.

## Native and browser builds

The same source builds for the machine and for WebAssembly. The differences, such as clocks, threads and processes, are named in `jaic`'s `platform` module rather than scattered as conditions.

## Building from source

`jaic-cli` has Cargo features for how LLVM is linked: `dynamic-llvm` (the default), `static-llvm` and `lazy-llvm` (what releases use). `--no-default-features` gives a `jaic` that only checks and interprets and needs no LLVM. See [building from source](../../building.md).
