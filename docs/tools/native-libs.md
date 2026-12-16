# Third-party native libraries

The stdlib binds libraries that no system ships: stb, lz4, meshoptimizer, FreeType, Dear ImGui, MojoShader, mbedTLS, SDL3, xxHash, mimalloc and a few of our own. `tools/native/build_native_libs.py` builds them from pinned, hash-checked sources into `target/native-libs/<os>-<arch>/`. Release archives ship the libraries for their platform, with licences under `licenses/<source>/`.

The pins and build recipes of the libraries are in `tools/bindings/sources.json`, the one file that pins every upstream source. The generated bindings read the headers of these libraries too, so each library's source is listed there with the other [header sources](native-bindings.md#header-sources), and `tools/bindings/sources.py update` moves a pin as it moves any other. Scripts read the file through `tools/toolkit/upstream.py`.

## Building the libraries

```sh
PYTHONPATH=tools python3 tools/native/build_native_libs.py                  # all
PYTHONPATH=tools python3 tools/native/build_native_libs.py stb_image        # one
PYTHONPATH=tools python3 tools/native/build_native_libs.py --platform windows-arm64
PYTHONPATH=tools python3 tools/native/build_native_libs.py --missing        # only what is not built yet
PYTHONPATH=tools python3 tools/native/build_native_libs.py mbedtls --platform linux-s390x
```

Building needs `cc`, `c++` and `ar` on macOS and Linux, and `clang`, `llvm-lib` and `llvm-nm` on Windows. The first build needs network access.

Output goes to the main checkout's `target/` even from a worktree, and `jaic` looks there too. After switching revisions, run `build_native_libs.py --missing`: it rebuilds a library whose sources changed, so a worktree at another revision does not use another's build. `dev.py setup`, the stdlib runner and the upstream smoke do the same. `jaic` itself does not check.

## Where jaic looks

`jaic` searches `target/native-libs/<os>-<arch>/` when it resolves a library name, for foreign calls under `-interp` and when linking. `JAIC_NATIVE_LIBS` replaces that directory. Each folder it lists must exist. One that does not is an error before the program runs.

The stb libraries in `target/production-bindings/native` (built by `tools/native_bindings/build_dependencies.py`) use the same `code` strings from the `libraries` of `sources.json`. Both directories export the same symbols, such as `jai_stbiw_free`.

## Not built here

Some libraries are the OS's or the user's to install, so they are not shipped: SDL2 on most platforms, libcurl, Vulkan, GL/EGL, Metal and Apple frameworks, X11, ALSA and Windows system libraries. wgpu-native is downloaded, not built (`tools/bindings/fetch_wgpu_native.py`, see [WebGPU](../extensions/webgpu.md)).

One source is used by tests only and is never built or shipped: the `meow_hash` header that `stdlib/meow_hash/tests/native/c-check.cpp` includes. Fetch it before the portable check (`build_portable.py meow --verify-native`):

```sh
PYTHONPATH=tools python3 tools/native/build_native_libs.py --fetch meow_hash
```

They land in `target/native-libs/sources/<name>/<revision>/`. The checks call `source_dir(name)`, which stops with this command when the header is missing or its hash differs.

## How the libraries are built

- `tools/bindings/sources.json` pins each source under `sources`: a repository and revision with an archive (URL, sha256 and the folder it unpacks to) or a sha256 per file, and the licence files. The URL and folder may use `{revision}` and `{version}`, so a bump changes the revision and the hashes only. Each library under `libraries` names its source and is a C unit or a list of `units` with `include`, `defines` and `cflags`. Extra fields cover support glue, repo-local files, `platforms` and `except` limits, and `prebuilt` downloads.
- Units compile once with `cc -O2 -fPIC` into `lib<name>.a` and `lib<name>.dylib` or `.so`.
- On Windows, the build uses clang with the static CRT and writes `<name>.lib` plus `<name>.dll`. MinGW cross builds produce static archives only. `jaic` finds them in `native-libs/windows-<cpu>-mingw/`.
- `--platform linux-x86|linux-arm|linux-s390x|linux-ppc64` cross-builds static archives only, with `<prefix>-gcc` and `<prefix>-ar` (`LINUX_CROSS_PREFIXES` in `tools/toolkit/platforms.py`, Debian's `gcc-<cpu>-linux-gnu`). Libraries with their own builder or official binaries (rpmalloc, SDL3, wgpu-native) are skipped. Name the libraries you need, since a C++ library needs `g++` for that CPU.
- The interpreter loads `<dir>/lib<name>.<dylib|so>` before the system search. The linker links `<dir>/lib<name>.a` by path, so executables are self-contained.
- C++ libraries (meshoptimizer, ImGui) build without exceptions, RTTI or the C++ runtime. `check_no_cxx_runtime` fails the build if an object needs it.
- mbedTLS is one library (crypto, X.509, TLS) with our config and glue in `tools/native/mbedtls/`; `jai_mbedtls.h` declares the glue, and [its bindings](native-bindings.md) are generated from it and the library's headers. SDL3 is built by CMake. SDL2 on Windows x64 is the official release.
- Each library's build writes a key of its sources to `.keys/<name>`: its entry under `libraries`, its pinned source, the files of its `local` folder and the build scripts.

## `@native` notes

Every library the stdlib binds that `sources.json` does not build says who provides it, with a note on the line that binds it:

```jai
libm :: #library,system "m"; @native(external)
native_runtime :: #library "crash-native/platform_io_windows_crash"; @native(runtime,windows)
```

The form is `@native(<kind>[,<os>...])`. The OS names limit which archives the note applies to. A library that `sources.json` builds needs no note.

| Kind | Meaning |
| --- | --- |
| `embedded` | compiled into `jaic` |
| `fetched` | pinned, checksum-verified download (wgpu-native) |
| `runtime` | C built into `stdlib/` while packaging |
| `packaged` | built by a script that places several files |
| `developer` | built by the developer checks next to their sources |
| `external` | the OS's, the SDK's or the user's |

`tools/ci/check_native_libs.py` requires every `#library`, `#system_library` and `#foreign_library` name under `stdlib/` to be built or to carry a note. Notes of one name must agree. Files written by generators get their notes from the generator (`tools/native/provided_libs.py`). Never add one by hand. The recipe for a `fetched`, `runtime` or `packaged` library is its entry in `RECIPES` there. `package_native_libs.py --dry-run` prints the commands.

The Windows crash provider (`tools/stdlib/build_platform_io_runtime.py`) writes its DLL and `.lib` static library (`--import-library` writes the DLL's import library as that `.lib` instead; MinGW cross builds need it), and `.exp` linker metadata under `stdlib/internal/runtime/crash-native/`. That directory ignores these generated outputs, so building the provider leaves the source checkout clean. Keep new provider output suffixes in its local `.gitignore`.

## Adding or changing a library

- **Bind a system library:** put `@native(external)` after the `;` of its `#library` line. The check names any undeclared file.
- **New library:** add the source under `sources`, with its `shasum -a 256` and licence files, and an entry under `libraries`. The name must match the Jai library name without `lib`. Add a runtime test under `tests/compiler/regressions/`.
- **Library written in this repo** (`jai_audio_output`, `portable_clipboard`): use `"source": "repo"` with `local` and `local_units`. It needs no download or licence entry.
- **rpmalloc:** profiles come from `ci-rpmalloc-profiles.json`. A new profile needs no change here.
