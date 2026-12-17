# Changing Third-party native libraries

Notes for changing the code behind [Third-party native libraries](../../../tools/native-libs.md).

## How the libraries are built

- `tools/bindings/sources.json` pins each source under `sources`: a repository and revision with an archive (URL, sha256 and the folder it unpacks to) or a sha256 per file, and the licence files. The URL and folder may use `{revision}` and `{version}`, so a bump changes the revision and the hashes only. Each library under `libraries` names its source and is a C unit or a list of `units` with `include`, `defines` and `cflags`. Extra fields cover support glue, repo-local files, `platforms` and `except` limits, and `prebuilt` downloads.
- Units compile once with `cc -O2 -fPIC` into `lib<name>.a` and `lib<name>.dylib` or `.so`.
- On Windows, the build uses clang with the static CRT and writes `<name>.lib` plus `<name>.dll`. MinGW cross builds produce static archives only. `jaic` finds them in `native-libs/windows-<cpu>-mingw/`.
- `--platform linux-x86|linux-arm|linux-s390x|linux-ppc64` cross-builds static archives only, with `<prefix>-gcc` and `<prefix>-ar` (`LINUX_CROSS_PREFIXES` in `tools/toolkit/platforms.py`, Debian's `gcc-<cpu>-linux-gnu`). Libraries with their own builder or official binaries (rpmalloc, SDL3, wgpu-native) are skipped. Name the libraries you need, since a C++ library needs `g++` for that CPU.
- The interpreter loads `<dir>/lib<name>.<dylib|so>` before the system search. The linker links `<dir>/lib<name>.a` by path, so executables are self-contained.
- C++ libraries (meshoptimizer, ImGui) build without exceptions, RTTI or the C++ runtime. `check_no_cxx_runtime` fails the build if an object needs it.
- mbedTLS is one library (crypto, X.509, TLS) with our config and glue in `tools/native/mbedtls/`; `jai_mbedtls.h` declares the glue, and [its bindings](../../../tools/native-bindings.md) are generated from it and the library's headers. SDL3 is built by CMake. SDL2 on Windows x64 is the official release.
- Each library's build writes a key of its sources to `.keys/<name>`: its entry under `libraries`, its pinned source, the files of its `local` folder and the build scripts.

## Adding or changing a library

- **Bind a system library:** put `@native(external)` after the `;` of its `#library` line. The check names any undeclared file.
- **New library:** add the source under `sources`, with its `shasum -a 256` and licence files, and an entry under `libraries`. The name must match the Jai library name without `lib`. Add a runtime test under `tests/compiler/regressions/`.
- **Library written in this repo** (`jai_audio_output`, `portable_clipboard`): use `"source": "repo"` with `local` and `local_units`. It needs no download or licence entry.
- **rpmalloc:** profiles come from `ci-rpmalloc-profiles.json`. A new profile needs no change here.
