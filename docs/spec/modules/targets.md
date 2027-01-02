# Targets and platforms

A target is the operating system and processor a program is compiled for, which can differ from the machine that compiles it.

[The build system](build-system.md) sets the target in a workspace's options.

## Compile targets

The compiler can generate x64 machine code directly, or it can emit LLVM intermediate representation and pass it to LLVM for the remaining compilation. `-os` and `-cpu` name 64-bit targets.[1][2]

## Target selection

A custom CPU target may be chosen without changing the operating-system target, which remains the current operating system until set explicitly. Setting the CPU target to `.CUSTOM` in the workspace options makes that workspace a cross-compiling workspace.[3][4]

```jai
options.cpu_target = .CUSTOM;
```

## Cross-compilation

When the target CPU or operating system differs from the host, Jai keeps host compile-time code apart from target runtime code, including user-level libraries. The metaprogram and the main program may import distinct builds of one library, built for different architectures, so sizes and definitions can diverge.[5][6]

In a cross build a plain `#run` describes the target, and it can call less than in a native build. `#run,host` describes and uses the build machine, and hands values back to the program.

## Platform-dependent code

Changing only the CPU target leaves `OS` as it was, so OS-dependent code takes the same branches. No byte-order constant is predefined; a program that needs one declares it from `CPU`, such as `TARGET_IS_LITTLE_ENDIAN :: CPU == .X64 || CPU == .ARM64;`, and can then require a little-endian target with the assertion below.[7][8]

```jai
#assert(TARGET_IS_LITTLE_ENDIAN);
```

## WebAssembly

`-os wasm` selects WebAssembly with the CPU target left custom, and builds a 64-bit module.[9] The language supports only 64-bit WebAssembly.[10] A 64-bit WASM workspace reports `ARCHITECTURE` as `.WASM64`, and its runtime has to support Memory64. Struct arguments on WASM follow the System V ABI, whichever platform hosts the compilation.[11]

## iOS

Not every module is prepared for iOS.[12]

## Extensions

[Target extensions](../extensions/targets-extensions.md): 32-bit WebAssembly.

[1]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:11:48
[2]: @raphael-luba-2026-05-14-artisan-hand-crafts-js-html-slop 3:12:43
[3]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 1:25:16
[4]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation 0:51:39
[5]: @jblow-2024-09-16-compiler-q-september-2024 0:05:34
[6]: @jblow-stream-2019-09-04-full-stack-parser-combinators-websockets 5:33:34
[7]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 0:53:00
[8]: @jblow-2022-01-18-game-engine-programming-simple-package-format 2:11:29
[9]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 1:30:23
[10]: @tsoding-daily-2025-01-18-jai-situation-insane 0:03:35
[11]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-jfadhzhge8 0:32:03
[12]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 0:52:02
