# Features

What you can do with the Jai compiler, the standard library and the tools in Jacket. Each line names a feature and links to the page that covers it. [Limitations](#limitations) at the end lists what is missing.

New here? [Install Jacket](#installing), then read [the book](book/README.md).

## The language

- [All of core Jai](spec/): types, procedures, structs, enums, unions, arrays, strings, pointers and casts, with the public source of each rule cited.
- [Polymorphism](spec/polymorphism/polymorphism.md): `$T` parameters, polymorphic structs, [baking arguments](spec/polymorphism/baking.md) and [`#modify`](spec/polymorphism/modify.md) to constrain or rewrite a procedure's types.
- [Macros](spec/macros/macros.md) and [`#code`](spec/macros/code-values.md): code that runs in its caller's scope, with [`for_expansion`](spec/statements/for-expansion.md) for custom loops.
- [The context](spec/memory/context.md) and [allocators](spec/memory/allocators.md): an implicit per-thread value that carries the allocator, the logger and temporary storage.
- [`defer`](spec/statements/defer.md), [`using`](spec/basics/using.md), [operator overloading](spec/expressions/operator-overloading.md) and [varargs](spec/procedures/varargs.md).
- [`Any` and type info](spec/types/type-info.md): inspect any type at run time or compile time.
- [Foreign code](spec/foreign/foreign.md): call C libraries, export procedures and link statically or dynamically.
- [SIMD, intrinsics and `#asm`](spec/foreign/intrinsics.md): `#asm` is x86-64 inline assembly, SSE through AVX-512, and `#asm ARM64` is arm64, with NEON and the CRC32, AES, SHA and LSE extensions. Compiled code holds the instructions as written, so the CPU must have them; at compile time and under `-interp` jaic computes them itself, on any machine. In a plain `#run`, `cpuid` and `xgetbv` describe the target's processor (the oldest it runs on, or what `llvm_options.target_system_cpu` and `target_system_features` name), and `#run,host` asks this machine's. A block that would be in a program for another CPU is an error: put it in `#if CPU == .X64` or `#if CPU == .ARM64`.
- [Runtime checks](tools/diagnostics.md) for overflow, array bounds, narrowing casts and missed `#complete` cases. A failure prints a call stack and the line.
- [Untyped float constants](extensions/float-locals.md) and [distinct types built from integers](extensions/distinct-from.md).

## Compile-time programming

- [`#run`](spec/compile-time/directives-run.md), [`#insert`](spec/compile-time/directives-insert.md) and [`#if`](spec/compile-time/static-if.md): compute values, generate code and branch on constants while compiling.
- [The compiler interface](spec/compile-time/compiler-interface.md): [metaprograms](spec/compile-time/metaprogram.md) with [workspaces](spec/compile-time/workspaces.md), compiler [messages](spec/compile-time/messages.md), [syntax trees](spec/macros/syntax-trees.md) and [plugins](spec/compile-time/plugins.md).
- [Build programs](spec/modules/build-system.md): a `build.jai` sets the output, the optimization level and which files make up the program. [Build recipes](book/build-recipes.md) show the common jobs.
- [Compile-time execution](spec/compile-time/compile-time-execution.md) can call C libraries, and C can call back into Jai, even from its own threads.
- [Compile-time limits](tools/compile-time-limits.md): a step budget and a deadline stop a runaway `#run`, and `-profile_runs` finds the slow one.
- [Services](extensions/service.md): long-lived helper programs that compile-time code can ask questions.

## The compiler, `jaic`

- [A command line](tools/cli.md) that builds, type-checks (`-check`) or runs a program in the interpreter (`-interp`). Every flag is in the [reference](reference/tools.md#compiling).
- [Native builds](targets/README.md): executables, shared libraries and static libraries for macOS, Linux and Windows on x86-64 and arm64.
- [Code generators](targets/README.md#code-generators): LLVM for optimized builds, and `direct`, jacket's own, for fast unoptimized ones.
- [Cross compiling](book/other-targets.md): `-os` and `-cpu` pick the target, and [`jacket toolchain`](targets/toolchain-discovery.md) says what a target still needs.
- [Windows](targets/windows.md): natively with the Microsoft toolchain, or from macOS and Linux with MinGW-w64.
- [Android](targets/android.md): `jacket build --target android` makes a debug-signed APK for arm64 and x86-64.
- [WebAssembly](targets/wasm-target.md): WASI commands in wasm64 or wasm32 that run under node, wasmtime or a browser, with green threads.
- [Experimental targets](book/other-targets.md): 32-bit x86 and ARM Linux, big-endian s390x and PowerPC64 Linux, and [freestanding boards](targets/embedded.md) (Cortex-M, AArch64, 8-bit AVR).
- [Sanitizers](targets/sanitizers.md): `-sanitize address,undefined` for native builds.
- [Debug information](targets/debug-info.md) for lldb, gdb and the Windows debuggers, and [visualizers](targets/debugger-visualizers.md) that show strings, arrays, `Any` and `Table` as Jai values.
- [Diagnostics](tools/diagnostics.md): code excerpts with labels, notes and suggested fixes, stable codes, and `jacket explain` for the meaning of each.
- [Compiler warnings for unused code](tools/jailint.md), with levels you set per project or per line.
- [Stack traces](tools/stack-traces.md) on crashes and failed assertions.
- [Doc comments](tools/doc-comments.md): Markdown above a declaration, shown in the editor and on the docs site.

## The build tool, `jacket`

- [`jacket.toml`](tools/jacket.md#jackettoml): one project file that the compiler, formatter, linter and language server share, with typo suggestions for unknown keys.
- [One front door](tools/jacket.md): `jacket new`, `build`, `run`, `check`, `fmt`, `lint` and `lsp` work anywhere inside a project.
- [Build profiles](tools/build-profiles.md): `--release` and your own `[profile.*]` tables, also [inside a metaprogram](extensions/build-profile.md).
- [An output folder](tools/output-folder.md) for everything a build writes, trimmed by `jacket clean`.
- [`jacket test`](tools/jacket-test.md): parallel tests with filters, retries, golden-output and compile-fail cases, coverage, and text, JSON or JUnit reports. [Testing chapter](book/testing.md).
- [`jacket bench`](tools/jacket-bench.md): criterion-style benchmarks with saved baselines and regression checks. [Benchmarking chapter](book/benchmarking.md).
- [`jacket doc`](tools/jacket-doc.md): an API reference site with search by name or signature and runnable examples. [Documenting chapter](book/documenting.md).
- [`jacket dep`](tools/dependencies.md): git dependencies pinned as submodules, with version ranges, a release-age policy and workspaces of several packages.
- [C and C++ libraries](tools/c-libraries.md): over 50 of them, such as SDL3, Box2D and SQLite, added by name with their Jai declarations.
- [`jacket migrate`](tools/jacket-migrate.md): rewrites older Jai code to the current language.
- [Settings you can inspect](tools/jacket.md#jackettoml): `jacket config show` prints the effective settings and where each came from.
- [Targets and boards](tools/jacket.md#targets): `[target.NAME]` tables with a runner, and built-in QEMU boards.
- [`jacket upgrade`](tools/jacket.md#upgrading) installs the latest release, and an [update notice](tools/update-notice.md) tells you when one exists.
- [Shell completions](reference/tools.md#shell-completions) for `jacket` and `jaic`.
- [Environment variables](tools/environment.md) and [prerequisites](tools/prerequisites.md), each with the message shown when one is missing.

## Formatting and linting

- [`jaifmt`](tools/jaifmt.md): a canonical, idempotent formatter that refuses to write output that would change the program. [Settings](tools/jaifmt-rules.md).
- [`jailint`](tools/jailint.md): rules that run on the type-checked program for likely bugs, unused code and unidiomatic code, with `--fix`.
- [Lint rules](reference/lint-rules.md): every rule with an example, configurable in `jacket.toml` or silenced with `// jailint: allow(rule)`.
- [Memory-safety checks](book/memory-safety.md) for freed, reset and moved memory.

## Editors

- [`jailsp`](editors/language-server.md): a language server with diagnostics, hover, completion with auto-import, go to definition, references, rename, signature help, semantic tokens, inlay hints, code actions, and run and debug lenses on tests and `main`.
- [Macro and `#insert` views](editors/language-server.md): see what macros, `#insert`, `#run` and `#if` expanded to.
- [`jacket.toml` support](editors/jacket-toml-in-the-editor.md): completion, hover and checks for the project file.
- [Workspace trust](editors/workspace-trust.md): an untrusted folder never runs its compile-time code.
- [VS Code](editors/vscode-extension.md), [Neovim](editors/neovim-plugin.md), [Emacs](editors/emacs.md), [Zed](editors/zed-extension.md) and [Helix](editors/other-editors.md).
- [The browser playground](tools/playground.md): the compiler and language server in WebAssembly, with [example workspaces](../examples/basics/README.md) and a Run button on every documentation example.

## The standard library

- The public modules: Basic, String, Hash_Table, File, Thread, Process, Math, Random, Sort, Compiler, Simp, GetRect, Sound_Player, Iprof, Print_Color, Socket and more, in the [API reference](https://jacket.matteopolak.com).
- [Bindings_Generator](tools/bindings-comments.md): bindings for C, C++ and Objective-C from real headers, with header comments kept as docs.
- [Bundled native libraries](tools/native-libraries.md): stb, lz4, FreeType, HarfBuzz, Dear ImGui, mbedTLS, mimalloc and others ship with releases.
- Memory debugger: leak reports and live-allocation views, enabled by the `MEMORY_DEBUGGER` parameter of `Basic`.

## Extensions

`stdlib/Extensions/` holds modules that only Jacket has, imported as `#import "Extensions/Name";`. [How they are organized](extensions/organization.md) and [the full index](extensions/README.md).

### Files, text and the system

- [`File`](extensions/file.md): files, folders, paths, atomic writes, listings, temp files, memory mapping, locks and disk space.
- [`Text`](extensions/text.md): strict UTF-8, search, split, trim, replace and number parsing.
- [`Unicode`](extensions/unicode.md): normalization and grapheme, word and sentence boundaries.
- [`Text_Buffer`](extensions/text-buffer.md): a piece-table buffer with undo and redo.
- [`Font`](extensions/font.md): font files, FreeType glyphs, HarfBuzz shaping of right-to-left and joined scripts, measuring, scalable SDF glyphs and embedding permissions.
- [`System`](extensions/system.md): environment variables, running programs and capturing their output, host and user name.
- [`Time`](extensions/time.md): civil time, instants, time zones and calendar-aware spans.
- [`Digest`](extensions/digest.md): MD5, SHA-1, SHA-2, CRC, xxHash, HMAC and HKDF.
- [`Hash_Map`](extensions/hash-map.md): a fast SwissTable hash map.
- [`Uuid`](extensions/uuid.md): parse, format and generate v3, v4, v5 and v7.
- [`Variant`](extensions/variant.md): a tagged union with named cases.
- [`Assets`](extensions/assets.md): load program files natively or over `fetch` in the playground.

### Data formats

- [`Json`](extensions/json.md): `to_json` and `from_json` generated from your types.
- [`Toml`](extensions/toml.md) and [typed TOML](extensions/toml-typed.md): TOML 1.1 reading and writing.
- [`Csv`](extensions/csv.md): streaming records and typed rows.
- [`Reflect`](extensions/reflect.md): notes read into structs.
- [`Protobuf`](extensions/protobuf.md): types and codecs generated from a `.proto` schema.
- [`Archive`](extensions/archive.md): bounded ZIP and TAR with safe extraction.
- [`Deflate`](extensions/deflate.md): DEFLATE, zlib and gzip.
- [`Regex`](extensions/regex.md): linear-time regular expressions with typed capture groups.
- [`Args`](extensions/args.md): a command-line parser generated at compile time.
- [`Gltf`](extensions/gltf.md): glTF and GLB models.
- [`Vt`](extensions/vt.md): a terminal escape-sequence parser.

### Networking and services

- [`Io`](extensions/io-engine.md): fibers, channels, TCP, UDP, files and deadlines over one completion engine, and [`Io_Uring`](extensions/io-uring.md) on Linux.
- [`Tls`](extensions/tls.md): TLS 1.2 and 1.3.
- [`Http`](extensions/http-codec.md): an HTTP/1 codec, [server](extensions/http-server.md), [client](extensions/http-client.md) and [HTTP/2](extensions/http2.md).
- [`WebSocket`](extensions/websocket.md) and [`Grpc`](extensions/grpc.md).
- [`Postgres`](postgres/README.md): a client with [typed queries](postgres/typed-queries.md) checked at compile time, an [ORM](postgres/orm.md), [schema generation](postgres/schema.md), [migrations](postgres/migrations.md) and a [managed throwaway server](postgres/managed.md).
- [`Web`](extensions/web.md): static sites from compile-time templates, which builds the `jacket doc` theme.
- [`Terminal`](extensions/terminal.md): a windowless terminal emulator (VT parser, screen grid, shell on a pseudoterminal) on macOS, Linux and Windows.

### Graphics, games and audio

- [`UI`](extensions/ui.md): native windows with a retained widget tree updated by signals ([how it works](extensions/ui-reactive.md)), and [`Desktop`](extensions/desktop.md) menus, file dialogs and IME.
- [`WebGPU`](extensions/webgpu.md): the `webgpu.h` API natively and in the browser.
- [SDL3](extensions/sdl3.md) and [raylib](extensions/raylib.md), any version, built by `jacket dep`.
- [`Image`](extensions/image.md): decode and encode common formats, resize, crop and rotate.
- [`Linear`](extensions/linear.md), [`Geometry`](extensions/geometry.md) and [`Spatial`](extensions/spatial.md): vector math, shape queries and spatial indexes.
- [`Color`](extensions/color.md), [`Ease`](extensions/ease.md), [`Noise`](extensions/noise.md) and [`Pack`](extensions/pack.md): color spaces, easing and springs, procedural noise, and packed GPU formats.
- [`Audio`](extensions/audio.md): WAV and Ogg Vorbis decoding, buffered playback and an SDL3 device.
- [`SIMD`](extensions/simd.md): portable vector types.

### Memory and performance

- [`Allocators`](extensions/allocators.md): frame arenas, a stack allocator, `Tlsf` and mimalloc, for different jobs.
- [`Iprof_Trace`](extensions/iprof-trace.md): per-frame profiling timelines.

### Testing and tooling

- [`Testing`](extensions/testing.md): `@test` procedures, checks, subtests and a leak-checking allocator.
- [`Fuzz`](extensions/fuzz.md): argument generators and fuzz runners.
- [`Jai_Format`](tools/jaifmt.md): the formatter as a library.
- [`Build_Profile`](extensions/build-profile.md) and [`String_Literal`](extensions/string-literal.md): helpers for build programs and compile-time errors.

### Embedded, WebAssembly and Android

- [`Embedded`](extensions/embedded.md): runtime, memory maps and boards for programs with no operating system.
- [`Android_App`](extensions/android-app.md): an Android native activity's window, assets and log.

## Installing

- [Homebrew, `install.sh`, PowerShell, Scoop and Nix](tools/install.md) for macOS, Linux and Windows on x86-64 and arm64.
- [Releases](tools/install.md): six archives per release with checksums. The VS Code extension and Neovim plugin download the toolchain for you.
- [Community chat](tools/community-chat.md) on Zulip.

## Limitations

- C's 16-byte `long double` exists only as `#jaic_type long_double`. C variadic calls cannot pass it, and under `-interp` C cannot call back into Jai code that takes one.
- WebAssembly builds run threads cooperatively, have no processes and use only pre-opened sockets and directories. They call only the common part of libm (`sin`, `pow` and `fmod` work, `sinh` and `cbrt` do not).
- The 32-bit, big-endian and freestanding targets, the `direct` backend and several audio, terminal and desktop modules are experimental and may change in any release.
- The Windows build of Jacket can't target AVR, s390x or PowerPC64.
- The editor features need a program the compiler can type-check, so a program that does not compile shows fewer of them.
- Every compile parses and checks the modules it imports again; nothing is cached between compiles.

Anything unsupported fails with a compile error and is never silently accepted.
