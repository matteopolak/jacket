# Targets and native builds

`jaic` builds for the machine it runs on by default. `-os` and `-cpu` (or `jacket build --target NAME`) pick another one.

## Where programs can run

| Target | Pages |
| --- | --- |
| macOS, Linux and Windows on x86-64 and arm64 | [Windows](windows.md), [toolchain discovery](toolchain-discovery.md) |
| Steam Deck | [Steam Deck](steam-deck.md) |
| Android on arm64 and x86-64 | [Android](android.md) |
| iPhone, iPad and the iOS simulator | [iOS](ios.md) |
| WebAssembly (WASI, wasm64 and wasm32) | [WebAssembly](wasm-target.md) |
| 32-bit x86 and ARM Linux, big-endian s390x and PowerPC64 Linux (experimental) | [Other targets](../book/other-targets.md) |
| Boards with no operating system: Cortex-M, AArch64, 8-bit AVR (experimental) | [Embedded](embedded.md) |
| The browser, for running programs under the interpreter | [The playground](../tools/playground.md) |

`jacket toolchain` lists every target name with the linker, libraries and runner this machine has for it, and `jacket toolchain check` says how to get what is missing ([toolchain discovery](toolchain-discovery.md)).

## Code generators

- **LLVM** writes optimized builds, and every build when you ask with `-backend llvm`.
- **Cranelift** writes unoptimized builds quickly. It hands LLVM any build it cannot write.
- **direct** (`-backend direct`) is jaic's own code generator for unoptimized builds. A build it cannot write fails instead of falling back. It is experimental.

Both Cranelift and LLVM builds carry debug information and keep frame pointers.

## Checking and debugging native programs

- [Sanitizers](sanitizers.md): `-sanitize address,undefined` finds memory errors and out-of-bounds indexes.
- [Debug information](debug-info.md): DWARF on macOS and Linux, CodeView on Windows, for lldb, gdb and the Visual Studio debuggers.
- [Debugger visualizers](debugger-visualizers.md): show Jai values the way Jai writes them. `jacket debugger` prints how to load them.
- [Stack traces](../tools/stack-traces.md) on crashes and failed assertions.

## Maintainer pages

How each code generator, the linker step and the C ABI work: [native internals](../maintainers/README.md#native-and-browser).
