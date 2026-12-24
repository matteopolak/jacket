# Other targets

Nothing about the calculator depends on the machine it was written on. The same source can be built to run in a browser, on a Raspberry Pi or on a microcontroller with no operating system, and most of the work is in getting the right tools onto your machine.

> [!WARNING]
> These targets and their APIs are experimental and may change in any release.

## What you can build for

| Target | `--target` | Pointers |
| --- | --- | --- |
| WebAssembly (WASI) | `wasm32-wasi` | 4 bytes |
| WebAssembly in a web page | `web` | 4 bytes |
| x86 Linux | `i686-unknown-linux-gnu` | 4 bytes |
| 32-bit ARM Linux | `armv7-unknown-linux-gnueabihf` | 4 bytes |
| Big-endian Linux (IBM Z, POWER) | `s390x-unknown-linux-gnu`, `powerpc64-unknown-linux-gnu` | 8 bytes |
| Arduino Uno | `Arduino_Uno` | 2 bytes |
| Cortex-M boards | `Mps2_An386`, `Mps2_An505` | 4 bytes |
| AArch64 bare metal | `Qemu_Virt_Aarch64` | 8 bytes |

The Windows `jaic` can't build for AVR or the big-endian targets.

## WebAssembly

WebAssembly is the easiest to try, since it needs a runtime such as [wasmtime](https://wasmtime.dev) and no cross toolchain. This program uses the calculator library and reports how wide its pointers are:

```jai fragment program=../examples/targets/wasm/calc/main.jai
main :: () {
    value, error := calculate("2 ^ 10 + 1", .[], .[],, allocator = temp);
    assert(!error);

    print("% with %-bit pointers\n", value, size_of(*void) * 8);
}
```

Your machine can't start a `.wasm` file by itself, so tell `jacket run` what can, with a target in `jacket.toml`:

```toml
[target.wasi]
triple = "wasm32-wasi"
runner = "wasmtime {exe}"
```

```console cwd=../examples/targets/wasm/calc cache
$ jacket run --target wasi
❯ calc  wasm32-unknown-wasi · jaic 0.47.0
  front end                 30 ms   12%
  prepare output           3.3 ms    1%
  codegen                   69 ms   27%  llvm 23.1.7 (fallback: Cranelift does not support the target `wasm32-unknown-wasi` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) · 10 threads
  link                     149 ms   59%  lld 23.1.7
  output                 target/out/wasi/debug/main.wasm
✓ built debug [unoptimized] in 0.26 s
  running    target/out/wasi/debug/main.wasm
1025 with 32-bit pointers
```

The library needed no changes. Code generation switched to LLVM, since the faster backend used for debug builds only covers desktop machines.

For a web page, `--target web` needs no table. It writes the module together with an `index.html` and the JavaScript that loads it, ready for any static server. A program in another folder of the project than its entry gets a site of its own, under `out/web/<profile>/<folder>`:

```sh
jacket build --target web main.jai
python3 -m http.server -d target/out/web/debug
```

What the program prints goes to the browser's console, and the page itself shows "Finished." when `main` returns. [WebAssembly](../targets/wasm-target.md) covers imports, exports and what a page provides to the program.

## 32-bit Linux

A Linux program links against the target's C library, so you need that and a compiler that can link for the CPU. On Debian or Ubuntu these are packages:

```sh
sudo apt install gcc-arm-linux-gnueabihf libc6-dev-armhf-cross qemu-user
```

On macOS and Windows there's nothing of the kind to install, so jacket can download the C library into its cache, and `clang` with `ld.lld` link against it:

```console cwd=../examples/targets/linux/hello cache
$ jacket toolchain add armv7-unknown-linux-gnueabihf
❯ toolchain  add armv7-unknown-linux-gnueabihf
  sysroot    ~/Library/Caches/jacket/toolchains/armv7-unknown-linux-gnueabihf/sysroot (cached)
✓ up to date
$ jacket build hello.jai --target armv7-unknown-linux-gnueabihf
❯ hello  armv7-unknown-linux-gnueabihf · jaic 0.47.0
  sysroot                ~/Library/Caches/jacket/toolchains/armv7-unknown-linux-gnueabihf/sysroot (jacket toolchain)
  front end                 17 ms    7%
  prepare output           1.8 ms    1%
  codegen                   40 ms   17%  llvm 23.1.7 (fallback: Cranelift does not support the target `armv7-unknown-linux-gnueabihf` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) · 10 threads
  link                     175 ms   75%  lld 23.1.7 via cc 21.0.0
  output                 target/out/armv7-unknown-linux-gnueabihf/debug/hello
✓ built debug [unoptimized] in 0.24 s
```

Copy the result to a Raspberry Pi, or run it under QEMU. Most of the standard library works on the 32-bit targets, though not all of it.

## Bare metal

With no operating system, something else has to provide startup code, a memory map, somewhere for `print` to go and a heap. A board module does, and your program adds one small procedure for the board to call on reset:

```jai fragment program=../examples/targets/board/blink/hello.jai
#import "Basic";
Board :: #import "Extensions/Embedded/Boards/Mps2_An386";

main :: () {
    print("Hello, world!\n");
}
```

```jai fragment program=../examples/targets/board/blink/hello.jai
#program_export "jai_start"
reset :: () #c_call #no_context {
    Board.start(main);
}
```

You'll need `ld.lld`, QEMU, and the compiler's builtins for the chip, which supply operations such as 64-bit division that it has no instruction for. If you have no embedded GNU toolchain to take them from, `jacket toolchain add` compiles them with LLVM's `clang` in a minute or two:

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain add thumbv7em-none-eabihf
❯ toolchain  add thumbv7em-none-eabihf
  builtins   compiler-rt 21.1.8 (cached)
✓ up to date
$ jacket run hello.jai --target Mps2_An386
❯ blink  aarch64-apple-darwin · jaic 0.47.0
  builtins               compiler-rt 21.1.8 (cached)
  script                 target/out/Mps2_An386/debug/hello.ld
  hello.jai                 37 ms   23%  build script
    compile                 16 ms   10%
    run                     21 ms   13%
  Target Program           126 ms   77%
    parse                  0.9 ms    1%
    type check             2.2 ms    1%
    compile-time code      3.4 ms    2%
    codegen                 23 ms   14%  llvm 23.1.7 (fallback: Cranelift does not support the target `thumbv7em-none-eabihf` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) · 10 threads
    link                    96 ms   59%  lld 23.1.7
  output                 target/out/Mps2_An386/debug/hello
✓ built debug [unoptimized] in 0.17 s
  running    target/out/Mps2_An386/debug/hello
Hello, world!
```

`jacket run` started the board in QEMU. `print` came out through the emulator's console, returning from `main` ends it with status 0, and a failed assert with 1.

For real hardware, describe the target in `jacket.toml` with a runner that flashes it, and give the program your board's linker script by calling `Embedded.link_for(*options, memory_map)` from its build file:

```toml
[target.nucleo]
triple = "thumbv7em-none-eabihf"
runner = "flash {exe}"     # whatever puts the program on your board
```

[Extensions/Embedded](../extensions/embedded.md) has the rest of the runtime, including interrupts, volatile access, flash image formats and how to add a board of your own.

## Portable code

Mostly this comes down to not assuming things. Read `size_of(*void)` instead of assuming 8, and put code that needs an operating system behind `#if OS != .NONE`, so that calling it on a board fails to compile. Two lint rules look for trouble of this kind:

```toml
[lint.rules]
narrow_pointers = "warn"   # pointer tricks that break below 64 bits
freestanding = "warn"      # heap use, OS-only imports and deep stacks on a board
```

`jacket test` accepts `--target` too and runs each test through that target's runner. On a board only unit tests run, so keep those in a folder of their own ([Tests on a board](../tools/jacket-test.md#tests-on-a-board)).

## Compile-time code in a cross build

A `#run` describes the target you are building for: `OS`, `CPU`, `#if`, `size_of`, and the files and processes of that OS. jaic answers the target's system calls on your machine where it can. When it can't, the error names the call.

What your machine can answer depends on it:

| Machine compiling | A plain `#run` for another OS can use |
|---|---|
| macOS, Linux | For a macOS or Linux target: files, processes, clocks, memory, locks, processor counts. For Windows: files, clocks, memory, threads, processor counts and environment variables. |
| Windows | For a macOS or Linux target: files and folders, the clock and calendar, sleeping, environment variables, memory, the page size, processor counts, threads, mutexes, semaphores, read-write locks, thread keys, and output. Not other processes. |

On Windows such code sees the drive's files as `/C:/...` (`C:/...` names them too), `chmod` can only make a file read-only, a symbolic link needs the permission Windows asks for, and two hard links to one file have different inode numbers.

Write `#run,host` for code that needs the machine doing the compiling, such as running a tool installed on it. Code that does this works from every machine:

```jai fragment
TARGET_OS :: #run OS;       // the target's
BUILDER   :: #run,host OS;  // this machine's
```

The lint rule `unportable_run` warns about a `#run` that not every machine can make, on whichever machine you run it:

```toml
[lint.rules]
unportable_run = "warn"
```

A `#run,host` sees the file's declarations, not the locals of the procedure around it, and hands back values: numbers, strings, arrays, enums and structs of them.

## Toolchains

Besides itself, `jaic` needs a linker for the target, the C library for a Linux target and the builtins for a chip. Jacket looks for them on your machine, by asking each tool what it can build for, so there's normally nothing to configure. `jacket toolchain` shows what it found:

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain
TARGET             FROM      TRIPLE                     LINKER                                      LIBRARIES                    RUNNER
host               -         aarch64-apple-darwin       /usr/bin/cc 21.0.0                          -                            -
Arduino_Uno        built in  avr-none-elf               /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  missing                      /opt/homebrew/bin/qemu-system-avr 11.1.4
Qemu_Virt_Aarch64  built in  aarch64-none-elf           /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  compiler-rt 21.1.8 (cached)  /opt/homebrew/bin/qemu-system-aarch64 11.1.4
Mps2_An386         built in  thumbv7em-none-eabihf      /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  compiler-rt 21.1.8 (cached)  /opt/homebrew/bin/qemu-system-arm 11.1.4
Mps2_An505         built in  thumbv8m.main-none-eabihf  /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  missing                      /opt/homebrew/bin/qemu-system-arm 11.1.4

Arduino_Uno: no builtins for avr-none-elf
note: run `jacket toolchain add avr-none-elf` to build its builtins, or install the AVR GNU toolchain with `brew install osx-cross/avr/avr-gcc`

Mps2_An505: no builtins for thumbv8m.main-none-eabihf
note: run `jacket toolchain add thumbv8m.main-none-eabihf` to build its builtins, or install the GNU Arm embedded toolchain with `brew install --cask gcc-arm-embedded`
```

When a build lacks something, it stops and says how to get it with your package manager. `jacket toolchain check` reports the same without building, and exits with a failure, which makes it a useful first step in CI:

```console cwd=../examples/targets/board/blink cache fails
$ jacket toolchain check Arduino_Uno
TARGET       FROM      TRIPLE        LINKER                                      LIBRARIES  RUNNER
Arduino_Uno  built in  avr-none-elf  /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  missing    /opt/homebrew/bin/qemu-system-avr 11.1.4

Arduino_Uno: no builtins for avr-none-elf
note: run `jacket toolchain add avr-none-elf` to build its builtins, or install the AVR GNU toolchain with `brew install osx-cross/avr/avr-gcc`
```

A build never downloads any of this. `jacket toolchain add` does, and each download is a fixed version whose checksum is verified. `jacket toolchain list` shows what's in the cache and `remove` deletes it.

A `jacket.toml` names targets and never the tools on one machine, which keeps a project buildable by someone whose tools live elsewhere. `{sysroot}` in a runner stands for whichever C library was found:

```toml
[target.pi]
triple = "armv7-unknown-linux-gnueabihf"
runner = "qemu-arm -L {sysroot} {exe}"
```

To force a particular tool for one build, pass `-linker`, `-sysroot` or `-compiler_rt`, or set `JAIC_LINKER`, `JAIC_SYSROOT` or `JAIC_COMPILER_RT`. [Toolchain discovery](../targets/toolchain-discovery.md) describes the lookup order, and [Embedded and freestanding targets](../targets/embedded.md) how linking works with no operating system.
