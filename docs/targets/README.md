# Targets and native builds

jacket builds for the machine it runs on unless you ask for something else, with `-os` and `-cpu`, a `-target` triple, or `jacket build --target NAME`:

```sh
jacket build main.jai -os windows
jacket build --target web main.jai
```

| Target | Pages |
| --- | --- |
| macOS, Linux and Windows on x86-64 and arm64 | [Windows](windows.md), [toolchain discovery](toolchain-discovery.md) |
| Steam Deck | [Steam Deck](steam-deck.md) |
| Android on arm64 and x86-64 | [Android](android.md) |
| iPhone, iPad and the iOS simulator | [iOS](ios.md) |
| WebAssembly: WASI, wasm64 and wasm32 | [WebAssembly](wasm-target.md) |
| Web pages, with `--target web` or `web64` | [Web builds](wasm-target.md#web-builds) |
| 32-bit x86 and ARM Linux, s390x and PowerPC64 Linux (experimental) | [Other targets](../book/other-targets.md) |
| Boards with no operating system: Cortex-M, AArch64, 8-bit AVR (experimental) | [Embedded](embedded.md) |
| The browser, running programs in the interpreter | [The playground](../tools/playground.md) |

`jacket toolchain` lists the target names with the linker, libraries and runner this machine has for each.

## What a cross build is missing

A build for another target that lacks something says what, and `jacket dep sync --target <target>` says the same when it needs the tool.

| Missing | Message |
| --- | --- |
| a library jacket builds | names it, the target and `jacket dep sync <file> --target <target>` ([library recipes](../tools/recipes.md#other-targets)) |
| a library jacket cannot build there | says why, and names no command |
| a C library of a standard library module | `jacket has no build of ... for <target>` under the linker's error |
| the linker or the Linux C library | ``install a Linux linker and C library with `apt install gcc-aarch64-linux-gnu` `` |
| MinGW-w64 | ``install MinGW-w64 with `apt install gcc-mingw-w64` `` |
| the Android NDK | the [download page](https://developer.android.com/ndk/downloads) and `ANDROID_NDK_HOME` ([Android](android.md)) |
| Apple's SDK | that only a Mac has it, and [Xcode's page](https://developer.apple.com/xcode/) |

The install command is the one for the package manager of the machine; without one, the message gives the download page. When `jacket dep sync` stops for a missing tool, `also missing:` notes list what else its targets lack.

## Code generators

LLVM writes optimized builds, and any build you ask it for with `-backend llvm`. Unoptimized builds come from `direct`, jacket's own code generator, which is quicker and hands over to LLVM [what it can't write](../maintainers/compiler/direct-backend.md#what-direct-leaves-to-llvm). A build that names it with `-backend direct` and that it can't write fails instead of being handed over. Both carry debug information and keep frame pointers.

## Finding bugs in a native program

- [Sanitizers](sanitizers.md) catch memory errors and out-of-bounds accesses.
- [Debug information](debug-info.md) covers lldb, gdb and the Visual Studio debuggers, and the [visualizers](debugger-visualizers.md) make them show Jai values as Jai writes them.
- [Stack traces](../tools/stack-traces.md) are printed for crashes and failed assertions.

How the code generators, the linking step and the C calling conventions work inside is in the [maintainer pages](../maintainers/README.md#compiler-and-native-back-ends).
