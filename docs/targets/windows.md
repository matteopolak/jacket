# Windows executables

jacket writes Windows executables, DLLs and static libraries for x86-64 and arm64, on Windows with Microsoft's toolchain or MinGW-w64, and from Linux and macOS with MinGW-w64.

```sh
jacket build main.jai -os windows              # x86-64
jacket build main.jai -os windows -cpu arm64   # Windows on Arm
```

The first writes `target/out/windows-x64/debug/main.exe`. A DLL is `jaic -os windows -shared`, and a static library comes from a [build program](../book/build-programs.md) that sets `output_type` to `.STATIC_LIBRARY`.

## Flags, environment and toolchains

The target is chosen with `-os windows` and `-cpu x64` or `arm64`, or with a full `-target <triple>`.

On Windows, building takes the Visual Studio Build Tools with the Windows SDK. jacket uses Visual Studio's `link.exe`, finding it without a developer prompt, and otherwise a Microsoft `link`, `clang` or `lld-link` from `PATH`. The `link` that comes with Git for Windows is a different program, and is skipped.

### MinGW-w64 on Windows

A Windows machine can build with GCC instead, such as the one from [WinLibs](https://winlibs.com). Put its `bin` folder on `PATH` and set `JACKET_TARGET` once:

```powershell
setx JACKET_TARGET x86_64-pc-windows-gnu
```

In a new terminal, `jacket build`, `check`, `run` and `test` then build for that target when the command doesn't name another one, and `jacket new hello` followed by `jacket run` works as it does with Visual Studio. Without the variable, `--target x86_64-pc-windows-gnu` does the same for one command. The programs run on any Windows machine of the same CPU.

### From Linux and macOS

Elsewhere you need MinGW-w64. For x86-64 that is `brew install mingw-w64`, or on Debian and Ubuntu `apt install gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64`. For arm64 it is [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases), since GCC has no arm64 Windows target.

`JAIC_LINKER` names a linker to use instead. A program called `link` or `lld-link` is given `link.exe`'s arguments, `clang-cl` gets them after `/link`, and anything else is driven like a C compiler. `JAIC_AR` names the archiver for static libraries.

Building jacket itself on Windows against the official LLVM archive has two more steps, the static C runtime and a script that prepares the archive; see [LLVM setup](../maintainers/tools/llvm-setup.md#ci-installs).
