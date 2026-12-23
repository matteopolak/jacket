# Toolchain discovery

Building for another system or for a bare board takes more than `jaic`: a linker for the target, the target's C library if it has an operating system, and compiler builtins if it has none. Jacket works out which tools to use from your machine and the target's triple, with nothing to configure. `jacket toolchain` lists what it found for each target, and [Other targets](../book/other-targets.md#toolchains) shows its output.

Jacket ships no linker and installs no system packages. It uses what you have (`cc`, `ld.lld`, `lld-link`, `link.exe`, `wasm-ld`, a GNU cross compiler), and when something is missing the error has a `note:` with the command for your package manager, or the `jacket toolchain add` command that fetches it. `jacket toolchain check` says the same without building.

## Where it looks

1. A flag, `-linker`, `-sysroot` or `-compiler_rt`, or else the variable `JAIC_LINKER`, `JAIC_SYSROOT` or `JAIC_COMPILER_RT`. A path that doesn't exist is an error. These are for CI and scripts, not for `jacket.toml`.
2. The system tool that handles the triple. jacket asks a candidate what it targets (`ld.lld --version`, `cc -dumpmachine`) without trusting its name.
3. Another installed tool that does, such as `clang --target=<triple>` with `ld.lld`, or a GNU driver like `arm-linux-gnueabihf-gcc`, `arm-none-eabi-gcc` or `avr-gcc`.
4. jacket's cache, filled by `jacket toolchain add`.

The order is fixed, and if none of these has the piece the build stops.

| Target | Linker | Libraries |
| --- | --- | --- |
| The machine itself | `cc` on macOS and Linux, `link.exe` on Windows | the system's |
| Another Linux | `cc --target=T` with `ld.lld`, or the GNU cross compiler | `/usr/<gnu-triple>`, or else the cached sysroot |
| Windows from macOS or Linux | `lld-link` or MinGW | MinGW's import libraries |
| [Android](android.md) | the NDK's `clang` and `lld`, found through `ANDROID_NDK_HOME` or `ANDROID_NDK_ROOT` | the NDK's, at API level 24 |
| wasm32 and wasm64 | `wasm-ld` | none |
| Bare boards | `ld.lld` | builtins, and the board's linker script |

For a board, the builtins are your override, or the LLVM installation's `libclang_rt.builtins.a` for the triple, or the `libgcc.a` of an installed `arm-none-eabi-gcc` or `avr-gcc`, or the cached build. Cortex-M0 and its Thumb-1 siblings (`thumbv6m`) are not supported.

A cross build in a terminal says which linker, sysroot and builtins it used. `-verbose` makes a build for your own machine say it too.

On a Mac, the linker, SDK and libclang all come from the one developer folder that `xcode-select` selects (`DEVELOPER_DIR` overrides it). If that folder lacks a piece you're told so, and it isn't taken from another installation.

Apple's `ld` can write different bytes for two links of the same objects when a program both calls `objc_msgSend` directly and links code that uses selector stubs, because it makes two slots for the symbol and either stub may take either; `-objc_stubs_small`, passed to the linker, makes one slot.

## What `jacket toolchain add` fetches

Every download is a fixed version checked against its SHA-256, goes only into jacket's cache (`XDG_CACHE_HOME` moves it), and happens only for this command: a build never touches the network. `jacket toolchain list` shows the cache and `jacket toolchain remove` deletes from it.

- For a Linux triple (ARMv7, AArch64, x86, x86-64 or s390x), a sysroot made from Debian bookworm's C library and kernel header packages.
- For a board's triple (`aarch64-none-elf`, `thumbv7em-none-eabihf`, `thumbv8m.main-none-eabihf`, `avr-none-elf`), compiler-rt's source, built with your `clang` and `llvm-ar`. It needs no cmake or shell, so it works on Windows too.

## Targets in `jacket.toml`

`jacket.toml` can name a target of your own. It says what to build and how to run it, never where a tool is:

```toml
[target.pi]
triple = "armv7-unknown-linux-gnueabihf"
runner = "qemu-arm -L {sysroot} {exe}"
stack-size = 8388608
gc-sections = true
```

With that, `jacket run --target pi` builds the program and runs it under QEMU. In `runner`, `{exe}` is the program, `{args}` the arguments for tests and `{sysroot}` whichever C library was found, which is only looked for when something runs.

The last two keys say what you want from the linker, and there is a third, `entry`, which names the symbol a program starts at. That one is for bare boards: a program with a C library has to start at the library's own entry point, and crashes if it is moved. jacket spells all three for whichever linker is in use:

| Key | `ld.lld` | MSVC and `lld-link` | Apple's `ld` | GNU compiler |
| --- | --- | --- | --- | --- |
| `gc-sections` | `--gc-sections` | `/OPT:REF` | `-Wl,-dead_strip` | `-Wl,--gc-sections` |
| `entry = S` | `--entry=S` | `/ENTRY:S` | `-Wl,-e,S` | `-Wl,--entry=S` |
| `stack-size = N` | `-z stack-size=N` | `/STACK:N` | `-Wl,-stack_size,0xN` | `-Wl,-z,stack-size=N` (`--stack,N` for MinGW) |

Arguments you pass with `-link_arg` or `additional_linker_arguments` are written the way `ld.lld` spells them and translated the same way. `JAIC_AR` names the archiver for static libraries.
