# Other targets

Jacket builds for 32-bit WebAssembly, 32-bit x86 and ARM Linux, big-endian Linux, and microcontrollers with no operating system, down to the 8-bit AVR with 16-bit pointers.
> [!WARNING]
> These targets and their APIs are experimental and may change in any release.

## What you can build for

| Target | `--target` | Pointers | Run it with |
| --- | --- | --- | --- |
| WebAssembly (WASI) | `wasm32-wasi` | 4 bytes | `wasmtime`, node |
| x86 Linux | `i686-unknown-linux-gnu` | 4 bytes | the machine itself, or `qemu-i386` |
| 32-bit ARM Linux (Raspberry Pi and friends) | `armv7-unknown-linux-gnueabihf` | 4 bytes | the machine itself, or `qemu-arm` |
| IBM Z Linux, big-endian | `s390x-unknown-linux-gnu` | 8 bytes | `qemu-s390x` |
| POWER Linux, big-endian | `powerpc64-unknown-linux-gnu` | 8 bytes | `qemu-ppc64` |
| Arduino Uno (AVR, 8-bit) | `Arduino_Uno` | 2 bytes | `qemu-system-avr` |
| Cortex-M4F board | `Mps2_An386` | 4 bytes | `qemu-system-arm` |
| Cortex-M33 board | `Mps2_An505` | 4 bytes | `qemu-system-arm` |
| AArch64 bare metal | `Qemu_Virt_Aarch64` | 8 bytes | `qemu-system-aarch64` |

The Windows `jaic` can't build for AVR, s390x or PowerPC64, because the LLVM it links has no backend for them ([backends](../maintainers/tools/llvm-setup.md#backends)).

## A 32-bit program in WebAssembly

WebAssembly needs no cross toolchain, only a runtime. Install [wasmtime](https://wasmtime.dev), then:

```jai fragment
#import "Basic";

main :: () {
    print("Pointers are % bits\n", size_of(*void) * 8);
}
```

Your machine can't start a WebAssembly file itself, so `jacket run` needs a runner for it. Set the target and its runner in `jacket.toml`:

```toml
[target.wasi]
triple = "wasm32-wasi"
runner = "wasmtime {exe}"
```

```console cwd=../examples/targets/wasm/hello cache
$ jacket run hello.jai --target wasi
> hello  wasm32-unknown-wasi . jaic 0.47.0
  toolchain              stdlib from checkout
  front end                 21 ms   11%
  prepare output            13 ms    7%
  codegen                   74 ms   41%  llvm 23.1.7 (fallback: Cranelift does not support the target `wasm32-unknown-wasi` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) . 10 threads
  link                      72 ms   40%  lld 23.1.7
  output                 target/out/wasi/debug/hello.wasm
+ built debug [unoptimized] in 0.19 s
  running    target/out/wasi/debug/hello.wasm
Pointers are 32 bits
```

`print`, strings, arrays and allocators follow the target's pointer size.

`jacket run --target wasm32-wasi`, with a triple and no table, builds the program and stops with a note showing the table to add.

## 32-bit Linux

Linux targets link against the target's C library, so you need its cross compiler and headers. On Debian or Ubuntu, for ARM:

```sh
sudo apt install gcc-arm-linux-gnueabihf libc6-dev-armhf-cross qemu-user
```

On macOS and Windows there is no such package, so fetch the C library into jacket's cache instead. `clang` and `ld.lld` link it ([Toolchains](#toolchains)):

```console cwd=../examples/targets/linux/hello cache
$ jacket toolchain add armv7-unknown-linux-gnueabihf
> toolchain  add armv7-unknown-linux-gnueabihf
  sysroot    ~/Library/Caches/jacket/toolchains/armv7-unknown-linux-gnueabihf/sysroot (cached)
+ up to date
```

Then build, and run the program on a Raspberry Pi or under QEMU (`qemu-arm -L /usr/arm-linux-gnueabihf ./hello` on Linux):

```console cwd=../examples/targets/linux/hello cache
$ jacket build hello.jai --target armv7-unknown-linux-gnueabihf
> hello  armv7-unknown-linux-gnueabihf . jaic 0.47.0
  toolchain              stdlib from checkout
  sysroot                ~/Library/Caches/jacket/toolchains/armv7-unknown-linux-gnueabihf/sysroot (jacket toolchain)
  front end                 20 ms    7%
  prepare output           2.1 ms    1%
  codegen                   44 ms   16%  llvm 23.1.7 (fallback: Cranelift does not support the target `armv7-unknown-linux-gnueabihf` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) . 10 threads
  link                     215 ms   76%  lld 23.1.7 via cc 21.0.0
  output                 target/out/armv7-unknown-linux-gnueabihf/debug/hello
+ built debug [unoptimized] in 0.29 s
```

For x86 on 64-bit x86 Linux, install `gcc-multilib`, build with `--target i686-unknown-linux-gnu`, and run the program directly.

Not all of the standard library works on these targets. The modules that pass their tests are listed per target in `tools/dev/` (`i686-roots.txt`, `armv7-roots.txt` and so on).

## Bare metal: a program with no operating system

A board module gives a program what an OS normally would: startup code, a memory map, a console and a heap. You write `main` as usual, plus one small function the board calls on reset.

You need:

- `ld.lld` (Homebrew `lld`, or Debian `lld`).
- QEMU (`qemu-system-arm` for the Cortex-M boards).
- The compiler-rt builtins for the chip, which cover things like 64-bit division and `float64` math on a 32-bit core. A GNU embedded toolchain's `libgcc.a` (`arm-none-eabi-gcc`) is used when installed. Otherwise `jacket toolchain add` compiles them in a minute or two with LLVM's `clang` and `llvm-ar` (`brew install llvm`, or `apt install clang llvm`).

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain add thumbv7em-none-eabihf
> toolchain  add thumbv7em-none-eabihf
  builtins   compiler-rt 21.1.8 (cached)
+ up to date
```

Then the program:

```jai fragment
#import "Basic";
Board :: #import "Extensions/Embedded/Boards/Mps2_An386";

main :: () {
    print("Hello, world!\n");
}

#program_export "jai_start"
reset :: () #c_call #no_context { Board.start(main); }
```

```console cwd=../examples/targets/board/blink cache
$ jacket run hello.jai --target Mps2_An386
> blink  aarch64-apple-darwin . jaic 0.47.0
  toolchain              stdlib from checkout
  builtins               compiler-rt 21.1.8 (cached)
  script                 target/out/Mps2_An386/debug/hello.ld
  hello.jai                 36 ms   27%  build script
    compile                 13 ms   10%
    run                     23 ms   18%
  Target Program            95 ms   73%
    parse                  3.7 ms    3%
    type check             4.6 ms    4%
    compile-time code      2.5 ms    2%
    codegen                 36 ms   28%  llvm 23.1.7 (fallback: Cranelift does not support the target `thumbv7em-none-eabihf` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) . 10 threads
    link                    48 ms   37%  lld 23.1.7
  output                 target/out/Mps2_An386/debug/hello
+ built debug [unoptimized] in 0.13 s
  running    target/out/Mps2_An386/debug/hello
Hello, world!
```

`jacket run` builds with the board, then starts it in QEMU. `print` goes out through the emulator's console, and when `main` returns the board exits with status 0. A failed assert exits with 1.

To give the target a short name, or to run on real hardware, add it to `jacket.toml`:

```toml
[target.dev]
board = "Mps2_An386"

[target.pico]
triple = "thumbv6m-none-eabi"
runner = "flash {exe}"     # whatever puts the program on your board
```

`jacket toolchain` lists every name `--target` accepts and whether this machine has what each needs; see [Toolchains](#toolchains).

## Tests on the target

`jacket test` takes the same `--target`, and runs each test through that target's runner:

```sh
jacket test --target Mps2_An386 --path tests/firmware
```

On a board, only unit tests run, and everything they import has to build without an OS. Keep them in a folder of their own.

## Writing code that works on every target

- If you need the pointer size, read `size_of(*void)`. Don't assume 8.
- Put OS-only code behind `#if OS != .NONE`. Calling it on a board is then a compile error, not a crash.
- Turn on the lint rules made for this, in `jacket.toml`:

  ```toml
  [lint.rules]
  narrow_pointers = "warn"   # pointer tricks that break below 64 bits
  freestanding = "warn"      # heap use, OS-only imports and deep stacks on a board
  ```

## Toolchains

To build for another OS or a microcontroller, `jaic` needs more than itself: a linker for the target, the target's C library for Linux targets, and the compiler builtins for targets with no OS. Jacket finds these on your machine with no configuration.


### What jacket looks for

| Target | Linker | Libraries |
| --- | --- | --- |
| Your own machine | `cc` on macOS and Linux, `link.exe` on Windows | the system's |
| Linux on another CPU | `clang` with `ld.lld`, or a GNU cross compiler such as `arm-linux-gnueabihf-gcc` | the system's cross packages, else a sysroot from `jacket toolchain add` |
| Windows from macOS or Linux | `lld-link`, or the MinGW compiler | MinGW's import libraries |
| WebAssembly | `wasm-ld` | none |
| Boards and bare metal | `ld.lld` | compiler builtins and the board's linker script |

Each tool is asked what it can build for (`ld.lld --version`, `cc -dumpmachine`), so it is found whatever its install path. Jacket ships no linker and never installs system packages.

The compiler builtins cover operations a small chip has no instruction for, such as 64-bit division or `float64` math on a 32-bit core. Jacket uses LLVM's builtins when your LLVM has them for the target, else `libgcc.a` from an installed `arm-none-eabi-gcc` or `avr-gcc`, else ones that `jacket toolchain add` built.

### See what was found

Cross and bare-metal builds print where each tool came from. Here the [bare-metal program](#bare-metal-a-program-with-no-operating-system) from above, built for a Cortex-M4F board:

```console cwd=../examples/targets/board/blink cache
$ jacket build hello.jai --target Mps2_An386
> blink  aarch64-apple-darwin . jaic 0.47.0
  toolchain              stdlib from checkout
  builtins               compiler-rt 21.1.8 (cached)
  script                 target/out/Mps2_An386/debug/hello.ld
  hello.jai                 39 ms   27%  build script
    compile                 19 ms   13%
    run                     20 ms   14%
  Target Program           107 ms   73%
    parse                  3.7 ms    3%
    type check             2.1 ms    1%
    compile-time code      2.5 ms    2%
    codegen                 39 ms   27%  llvm 23.1.7 (fallback: Cranelift does not support the target `thumbv7em-none-eabihf` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)) . 10 threads
    link                    59 ms   41%  lld 23.1.7
  output                 target/out/Mps2_An386/debug/hello
+ built debug [unoptimized] in 0.15 s
```

Builds for your own machine print these lines only with `-v`.

`jacket toolchain` lists every target you can build for, with what each needs and whether this machine has it:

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

### When something is missing

The build stops with a note that says how to get it, for the package manager it finds (`brew`, `apt`, `dnf`, `pacman` or `winget`). Run the command, then build again.

Two things have no package on most systems: a Linux C library for another CPU (on macOS and Windows), and compiler builtins for a chip. For those the note gives a `jacket toolchain add` command:

```console cwd=../examples/targets/linux/hello cache
$ jacket build hello.jai --target aarch64-unknown-linux-gnu
> hello  aarch64-unknown-linux-gnu . jaic 0.47.0
  toolchain              stdlib from checkout
  sysroot                ~/Library/Caches/jacket/toolchains/aarch64-unknown-linux-gnu/sysroot (jacket toolchain)
  front end                 22 ms   16%
  prepare output           5.5 ms    4%
  codegen                   14 ms   10%  cranelift 0.134.4 . 10 threads
  link                      95 ms   69%  lld 23.1.7 via cc 21.0.0
  output                 target/out/aarch64-unknown-linux-gnu/debug/hello
+ built debug [unoptimized] in 0.14 s
```

`jacket toolchain check` reports the same for any target without building, here an Arduino Uno with no AVR builtins installed:

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain check Arduino_Uno
TARGET       FROM      TRIPLE        LINKER                                      LIBRARIES  RUNNER
Arduino_Uno  built in  avr-none-elf  /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  missing    /opt/homebrew/bin/qemu-system-avr 11.1.4

Arduino_Uno: no builtins for avr-none-elf
note: run `jacket toolchain add avr-none-elf` to build its builtins, or install the AVR GNU toolchain with `brew install osx-cross/avr/avr-gcc`
```

### `jacket toolchain add`

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain add armv7-unknown-linux-gnueabihf thumbv7em-none-eabihf
> toolchain  add armv7-unknown-linux-gnueabihf
  sysroot    ~/Library/Caches/jacket/toolchains/armv7-unknown-linux-gnueabihf/sysroot (cached)
+ up to date
> toolchain  add thumbv7em-none-eabihf
  builtins   compiler-rt 21.1.8 (cached)
+ up to date
```

- **A Linux target** gets a sysroot: a fixed set of Debian packages (the C library, its headers and the kernel headers) downloaded and unpacked into jacket's cache.
- **A target with no OS** gets the compiler builtins, compiled from a fixed LLVM release with your installed `clang` and `llvm-ar` (`brew install llvm`, or `apt install clang llvm`). It takes a minute or two; later runs say `(cached)`.

An `add` for something the cache already holds says `(cached)` and downloads nothing. This is the only jacket command that downloads anything. Builds never do. Every download is a pinned version checked against its SHA-256.

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain list
~/Library/Caches/jacket/toolchains
TARGET                         SYSROOT   BUILTINS
aarch64-none-elf               -         compiler-rt 21.1.8
aarch64-unknown-linux-gnu      yes       -
armv7-unknown-linux-gnueabihf  yes       -
i686-unknown-linux-gnu         yes       -
thumbv7em-none-eabihf          -         compiler-rt 21.1.8
```

`jacket toolchain remove TARGET` deletes one target's entry, and `--all` empties the cache.

The cache is `jacket/toolchains` in your user cache folder (`~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` on Linux, `%LOCALAPPDATA%` on Windows).

### In CI

`jacket toolchain check` exits with a failure, and the same notes, when something a target needs is missing. `--tool` adds a program such as an emulator:

```console cwd=../examples/targets/board/blink cache
$ jacket toolchain check thumbv7em-none-eabihf --tool qemu-system-arm
TARGET                 FROM      TRIPLE                 LINKER                                      LIBRARIES                    RUNNER
thumbv7em-none-eabihf  built in  thumbv7em-none-eabihf  /opt/homebrew/opt/lld@23/bin/ld.lld 23.1.7  compiler-rt 21.1.8 (cached)  -
qemu-system-arm: /opt/homebrew/bin/qemu-system-arm
```

### `jacket.toml` stays portable

`jacket.toml` lists targets, never a machine's tools. Anyone can build the same project with the tools they have:

```toml
[target.pi]
triple = "armv7-unknown-linux-gnueabihf"
runner = "qemu-arm -L {sysroot} {exe}"
stack-size = 8192
gc-sections = true
```

- `stack-size`, `entry` and `gc-sections` are written once, and jacket passes them in the form the chosen linker expects.
- `{sysroot}` in a runner is the sysroot jacket found, so the same line works with the system's cross packages or a cached sysroot.

To use a specific tool for one build, use a flag or environment variable instead. These belong in scripts and CI, not in `jacket.toml`:

| Flag | Variable | Picks |
| --- | --- | --- |
| `-linker` | `JAIC_LINKER` | the linker or compiler driver |
| `-sysroot` | `JAIC_SYSROOT` | the sysroot folder for a Linux target |
| `-compiler_rt` | `JAIC_COMPILER_RT` | the builtins archive for a target with no OS |

A path that doesn't exist is an error, never a reason to look elsewhere.

## Where to go next

- [Extensions/Embedded](../extensions/embedded.md): the runtime, memory maps, `volatile_load` and `volatile_store`, interrupts, flash images (`.bin`, `.hex`, `.uf2`) and how to add your own board.
- [Embedded and freestanding targets](../targets/embedded.md): how linking works with no OS, and every setting.
- [WebAssembly](../targets/wasm-target.md): imports, exports and running in a browser.
- [Targets](../maintainers/compiler/targets.md): the exact layout and calling convention of each target.
- [Tests on a board](../tools/jacket-test.md#tests-on-a-board).
- [Toolchain discovery](../targets/toolchain-discovery.md): the full lookup order, how the downloads are pinned, and how to change it.
- [Tools](../reference/tools.md#compiling): the `jacket toolchain` flags.
