# Features

Jacket is a compiler, a build tool, a formatter, a linter, a language server and a standard library for Jai. This page says what each one does. What is missing is under [limitations](#limitations).

To try it, [install Jacket](tools/install.md) and read [the book](book/README.md).

## The language

`jaic` covers [core Jai](spec/): [polymorphism](spec/polymorphism/polymorphism.md), [macros](spec/macros/macros.md), [the context](spec/memory/context.md) and allocators, [type information](spec/types/type-info.md), [operator overloading](spec/expressions/operator-overloading.md), [calls to and from C](spec/foreign/foreign.md), and [SIMD and `#asm`](spec/foreign/intrinsics.md) for x86-64 and arm64. [Runtime checks](tools/diagnostics.md) catch overflow, out-of-bounds accesses, narrowing casts and missed cases, and print where it happened.

Code can run while it compiles. [`#run`](spec/compile-time/directives-run.md), [`#insert`](spec/compile-time/directives-insert.md) and [`#if`](spec/compile-time/static-if.md) compute values and generate code, a [metaprogram](spec/compile-time/metaprogram.md) reads the compiler's messages and drives [workspaces](spec/compile-time/workspaces.md), and a [build program](spec/modules/build-system.md) decides how a program is built. Compile-time code can call C libraries, and [limits](tools/compile-time-limits.md) stop a `#run` that never ends.

## The compiler

[`jaic`](tools/cli.md) builds a program, type-checks it (`-check`) or runs it in the interpreter (`-interp`). It writes executables and shared and static libraries, with LLVM for optimized builds and its own faster code generator for unoptimized ones. Errors have stable codes, labelled excerpts and suggested fixes, crashes print [stack traces](tools/stack-traces.md), and programs carry [debug information](targets/debug-info.md) with [visualizers](targets/debugger-visualizers.md) for Jai values. [Sanitizers](targets/sanitizers.md) work on macOS and Linux.

## Targets

- macOS, Linux and [Windows](targets/windows.md) on x86-64 and arm64, and cross builds between them.
- [Android](targets/android.md) and [iOS](targets/ios.md) apps.
- [WebAssembly](targets/wasm-target.md), as WASI commands, web pages or bare modules.
- The [Steam Deck](targets/steam-deck.md), with a Linux build.
- Experimental: [32-bit and big-endian Linux](book/other-targets.md) and [boards with no operating system](targets/embedded.md).

[`jacket toolchain`](targets/toolchain-discovery.md) says what your machine still needs for a target.

## The build tool

[`jacket`](tools/jacket.md) creates, builds, runs, checks, formats and lints a project described by one [`jacket.toml`](tools/jacket.md#jackettoml), with [build profiles](tools/build-profiles.md). It also:

- runs [tests](tools/jacket-test.md) in parallel, with filters, golden output, coverage and JUnit reports;
- runs [benchmarks](tools/jacket-bench.md) against saved baselines;
- generates an [API reference site](tools/jacket-doc.md) from doc comments;
- manages [dependencies](tools/dependencies.md) as git submodules with version ranges and workspaces;
- builds [C and C++ libraries](tools/c-libraries.md) by name, with their Jai declarations;
- [rewrites older code](tools/jacket-migrate.md) to the current language;
- [upgrades itself](tools/jacket.md#upgrading).

## Formatting and linting

[`jaifmt`](tools/jaifmt.md) formats a program one way and refuses output that would change its meaning. [`jailint`](tools/jailint.md) runs [rules](reference/lint-rules.md) on the type-checked program for likely bugs, unused code and unidiomatic code, fixes many of them with `--fix`, and includes [memory-safety checks](book/memory-safety.md).

## Editors

The [language server](editors/language-server.md) gives diagnostics, hover, completion with imports, navigation, rename, inlay hints, code actions, views of what macros and `#insert` expanded to, and run and debug links on tests and `main`. It never runs the code of a [folder you haven't trusted](editors/workspace-trust.md). There are setups for [VS Code](editors/vscode-extension.md), [Neovim](editors/neovim-plugin.md), [Emacs](editors/emacs.md), [Zed](editors/zed-extension.md) and [Helix](editors/other-editors.md). The [playground](tools/playground.md) runs the compiler and server in a browser.

## The standard library

The standard library is written in Jai and covers the usual modules, such as Basic, String, File, Thread, Math, Hash_Table, Compiler, Simp and GetRect. The [API reference](https://jacket.matteopolak.com) documents them, [bindings](tools/doc-comments.md#header-comments-in-generated-bindings) come from real C headers, and releases ship [native libraries](tools/c-libraries.md#libraries-already-in-the-install).

[Extensions](extensions/README.md) are modules that only Jacket has: files and data formats, networking and PostgreSQL, user interfaces, graphics and audio, memory, testing and embedded targets.

## Limitations

- C's 16-byte `long double` exists only as `#jaic_type long_double`. C variadic calls can't pass it, and under `-interp` C can't call back into Jai code that takes one.
- WebAssembly builds run threads cooperatively, have no processes, use only pre-opened sockets and directories and have only part of libm (`sin` and `pow` work, `sinh` and `cbrt` don't).
- The 32-bit, big-endian and freestanding targets, the `direct` backend and several audio, terminal and desktop modules are experimental and may change in any release.
- The Windows build of Jacket can't target AVR, s390x or PowerPC64.
- The editor features need a program that type-checks, so one that doesn't shows fewer of them.

Anything unsupported fails with a compile error and is never silently accepted.
