# Targets and platforms

Targets, cross-compilation and platform selection.

## Target selection

The CPU target and the operating-system target are set separately. Choosing a custom CPU target leaves the operating-system target as the host's operating system, provided the operating-system target has not been set explicitly. When compiling on macOS with only the CPU target changed, OS-dependent code still selects its macOS branches. The operating-system target alone determines which operating-system branches are chosen. Assigning the custom value to the CPU target option marks the workspace as one that cross-compiles, as the following assignment shows. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:25:16] [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 0:51:39] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:53:00]

```jai
options.cpu_target = .CUSTOM;
```

## Compile-time target constants

The operating-system target is available at compile time as the constant `OS`, which can be compared with values such as `.WINDOWS`. The following assertion requires the operating-system target to be Windows. [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 0:42:02]

```jai
#assert(OS == .WINDOWS);
```

A compile-time assertion on `TARGET_IS_LITTLE_ENDIAN` requires the target to be little-endian. The following line is an example of such an assertion. [@jblow-2022-01-18-game-engine-programming-simple-package-format, 2:11:29]

```jai
#assert(TARGET_IS_LITTLE_ENDIAN);
```

## Compilation targets

The compiler can compile directly to x64 machine code, or it can emit LLVM intermediate representation for LLVM to compile further. Only 64-bit systems are targeted, so 32-bit targets are not supported. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:11:48] [@raphael-luba-2026-05-14-artisan-hand-crafts-js-html-slop, 3:12:43]

## WebAssembly

WASM is supported only as a 64-bit target, and WASM32 is not officially supported. Compiling for WASM requires memory 64 support to be enabled. The WASM operating system can be selected as the operating-system target while the CPU target is custom. When compiling for the WASM operating system, struct arguments follow the System V ABI, whatever the host platform. [@tsoding-daily-2025-01-18-jai-situation-insane, 0:03:31] [@tsoding-daily-2025-01-18-jai-situation-insane, 0:03:41] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:30:23] [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-jfadhzhge8, 0:32:03]

## Cross-compilation

Compiling for a target that differs from the current operating system or CPU creates a target workspace and a host shadow workspace for that target. A metaprogram that compiles for several targets gets a target workspace and a corresponding host workspace for each target. Each target's host workspace is isolated from the others, so a `run host` in one does not cause side effects in another. An operation that cannot happen in the target workspace, such as certain runs, happens in the host shadow workspace, and its results are copied into the target workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:14:01] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:32:02] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:32:15] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:14:58]

When compiling for a different target CPU or operating system, host compile-time code is distinguished from target runtime code, including their user-level libraries. A metaprogram and the main program can import different versions of a library for different architectures, and these versions can differ in size or in definition. Cross-compiling can impose constraints beyond those of compiling for the host. [@jblow-2024-09-16-compiler-q-september-2024, 0:05:34] [@jblow-stream-2019-09-04-full-stack-parser-combinators-websockets, 5:33:34] [@jblow-stream-2023-06-28-programming-language-user-q, 0:51:15]

## Platforms

The compiler runs on Linux. Compiling for iOS is not blocked by the compiler, although modules may not be prepared for iOS. Linking a Windows executable generally requires `kernel32.lib`, unless the program makes system calls directly. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 2:02:16] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:52:02] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:48:29] [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:25:58]
