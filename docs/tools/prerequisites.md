# Prerequisites

The programs and folders that `jacket`, `jaic`, `jaifmt`, `jailint` and `jailsp` need on your machine, and the message each command prints when one is missing.

## What each command needs

| Need | Needed by | When missing |
| --- | --- | --- |
| C driver, linker (`cc`, `ld.lld`, `lld-link`, `link.exe`, `wasm-ld`), cross driver, sysroot, builtins | `jaic`, and `jacket build`, `run` and `test` for a native or cross target | `error: no linker for TRIPLE`, with a package note or `jacket toolchain add`. See [toolchain discovery](../targets/toolchain-discovery.md). |
| `clang`, `llvm-ar` | `jacket toolchain add` for a freestanding target | `Missing`, with the `clang` package note; a clang without the target's LLVM backend (AVR needs one built with it) fails naming the backend and what to install |
| `dsymutil` | `jaic` builds with debug information on macOS. An unoptimized build keeps its object files and does not need it. | An error before compiling, with the Xcode tools note and the `-no_debug_info` flag. Homebrew's `llvm` is keg-only, so the note does not suggest it. |
| `jaic`, `jaifmt`, `jailint`, `jailsp` | `jacket` commands that start them | `jacket` starts the copy next to itself and never one on `PATH`, so a build of `jacket` cannot run an older installed `jaic`. The error names the command and points at the installers. |
| standard library folder | Every compile, `jailint`, `jailsp` and `jaic -print_stdlib`. Set `JAIC_STDLIB`, or keep `stdlib/` beside the executable. A build made from a checkout also reads that checkout's `stdlib/`. | `error[cli-failure]: cannot find the standard library`, with a note naming `JAIC_STDLIB` |
| `git` | `jacket migrate --apply` in a repository, and `jacket dep` (see [dependencies](dependencies.md)) | An error with an install note |
| `curl`, `tar` | `jacket upgrade`, `jacket toolchain add` | An error with an install note, before any download or prompt. `toolchain add` also checks the cache folder first. |
| user cache folder (`XDG_CACHE_HOME`, `LOCALAPPDATA`) | `jacket toolchain add`, `jacket test` | An error naming the folder and the variable that moves it |
| runner (`wasmtime`, `qemu-*`, `node`, or a path) | `jacket test --runner`, `--target`, and board runners | An error with an install note for the program, before any build |
| `node` | `jacket doc --runtime` | An error with an install note when the arguments are read. Drop `--runtime` to avoid it. |
| `python3` | `jacket test`, only when it must build a missing native test library | An error before any test is built, with an install note and the command to run by hand |
| `llvm-dwarfdump` | `jacket test --coverage` | An error with the LLVM install note. Set `LLVM_PREFIX` to point at an install. |

## When something is missing

Every command checks its prerequisites before it does any work or changes any state. If one is missing, the command exits with an `error:` line that names the need and the command that needs it, then a `note:` line with the next step:

```
error: `curl` is not installed, and `jacket toolchain add` needs it
note: install curl with `apt install curl`
```

The note is one of these:

- The install command for the detected package manager (`brew`, `apt`, `dnf`, `pacman` or `winget`).
- The flag or environment variable to set.
- `jacket toolchain add`.

Jacket never runs the command in the note, and it never falls back to a different tool.
