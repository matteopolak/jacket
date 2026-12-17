# Native Windows executables

`jaic` writes Windows executables, DLLs and static libraries for x86-64 and arm64: natively on a Windows host with the Microsoft toolchain, or cross-compiled from macOS and Linux with MinGW-w64.

```
jacket build main.jai -os windows              # x64
jacket build main.jai -os windows -cpu arm64   # Windows on Arm
```

## Flags, environment and toolchains

- `-os windows`, `-cpu x64|arm64`, `-target <triple>`.
- `JAIC_LINKER`: a program named `link` or `lld-link` gets `link.exe` arguments; `clang-cl` uses its `/link` boundary; others get C-driver arguments. `JAIC_AR`: archiver.
- Cross builds need MinGW-w64 for x64 (`brew install mingw-w64`, `apt install gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64`) and llvm-mingw for arm64. On Windows you need the Visual Studio build tools or the Windows SDK.
- Building `jaic` itself on Windows against the official LLVM archive: link the static CRT (`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS=-C target-feature=+crt-static`, or the AARCH64 variable; the build stops with this line in its message if the flag is missing, because the two C runtimes crash when mixed) and run `tools/ci/windows-llvm/prepare.sh` on the archive ([LLVM setup](../maintainers/tools/llvm-setup.md#ci-installs)).
