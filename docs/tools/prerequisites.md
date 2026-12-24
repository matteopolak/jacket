# Prerequisites

Besides themselves, `jacket`, `jaic`, `jaifmt`, `jailint` and `jailsp` need a few programs and folders for some jobs. A command checks for what it needs before doing any work or changing anything, and if something is missing it stops with an `error:` naming the need and the command, followed by a `note:` with the next step:

```text
error: `curl` is not installed, and `jacket upgrade` needs it
note: install curl with `apt install curl`
```

The note is an install command for the package manager you have (`brew`, `apt`, `dnf`, `pacman` or `winget`), a flag or environment variable to set, or `jacket toolchain add`. Jacket never runs it for you and never substitutes another tool.

| Need | Needed by | When it's missing |
| --- | --- | --- |
| C driver and linker (`cc`, `ld.lld`, `lld-link`, `link.exe`, `wasm-ld`), cross driver, sysroot, builtins | `jaic`, and `jacket build`, `run` and `test`, for a native or cross target | `error: no linker for TRIPLE`, with the package or `jacket toolchain add` ([toolchain discovery](../targets/toolchain-discovery.md)) |
| development files of a system library a module links (X11, GL, ALSA, curl, SDL2, ...) | a Linux link for this machine | the linker's error, then a note with the packages and the command that installs them |
| `clang`, `llvm-ar` | `jacket toolchain add` for a freestanding target | the `clang` package; a clang without the target's backend (AVR needs one built with it) fails naming the backend and what to install |
| `dsymutil` | `jaic` builds with debug information on macOS (an unoptimized one keeps its object files and doesn't need it) | an error before compiling, pointing at the Xcode tools and `-no_debug_info` (not at Homebrew's `llvm`, which is keg-only) |
| `jaic`, `jaifmt`, `jailint`, `jailsp` | the `jacket` commands that start them | an error naming the command and the installers; `jacket` only starts the copy beside itself, so it can't run an older one from `PATH` |
| the standard library | every compile, `jailint`, `jailsp` and `jaic -print_stdlib` | `error[cli-failure]: cannot find the standard library`; keep `stdlib/` beside the executable or set `JAIC_STDLIB` (a build from a checkout also reads the checkout's) |
| `git` | `jacket migrate --apply` in a repository, and [`jacket dep`](dependencies.md) | an error with the install command |
| `curl`, `tar` | `jacket upgrade`, `jacket toolchain add` | an error before any download or prompt |
| a user cache folder (`XDG_CACHE_HOME`, `LOCALAPPDATA`) | `jacket toolchain add`, `jacket test` | an error naming the folder and the variable that moves it |
| a runner (`wasmtime`, `qemu-*`, `node` or a path) | `jacket test --runner`, `--target` and board runners | an error with the install command, before any build |
| `node` | `jacket doc --runtime` | an error when the arguments are read; leaving out `--runtime` avoids the need |
| `python3` | `jacket test`, only to build a missing native test library | an error before any test is built, with the command to run yourself |
| `llvm-dwarfdump` | `jacket test --coverage` | an error with how to install LLVM, or set `LLVM_PREFIX` to one you have |
| libclang, LLVM 21 or newer | `generate_bindings`, and `jacket` building a library at a version or for a target a release does not ship | an error with the install command ([library recipes](recipes.md#libclang)) |
