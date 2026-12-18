# Third-party native libraries

The stdlib binds libraries that no system ships: stb, lz4, meshoptimizer, FreeType, Dear ImGui, MojoShader, mbedTLS, SDL3, xxHash, mimalloc and a few of our own. `tools/native_libs/build_native_libs.py` builds them from pinned, hash-checked sources into `target/native-libs/<os>-<arch>/`. Release archives ship the libraries for their platform, with licences under `licenses/<source>/`.

The pins and build recipes of the libraries are in `tools/bindings/sources.json`, the one file that pins every upstream source. The generated bindings read the headers of these libraries too, so each library's source is listed there with the other [header sources](native-bindings.md#header-sources), and `tools/bindings/sources.py update` moves a pin as it moves any other. Scripts read the file through `tools/toolkit/upstream.py`.

## Building the libraries

```sh
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py                  # all
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py stb_image        # one
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py --platform windows-arm64
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py --missing        # only what is not built yet
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py mbedtls --platform linux-s390x
```

Building needs `cc`, `c++` and `ar` on macOS and Linux, and `clang`, `llvm-lib` and `llvm-nm` on Windows. The first build needs network access.

`--platform wasm-wasm32` and `--platform wasm-wasm64` build static archives with the pinned LLVM's `clang` and `llvm-ar`, on any host, for the libraries whose entry in `sources.json` has a `wasm` section (FreeType). A wasm build has no C library headers: it compiles freestanding against `tools/native_libs/wasm/`, whose C functions jaic's wasm runtime (`stdlib/internal/wasi-runtime`) defines, plus the `defines` and `units` of the `wasm` section. Setjmp and longjmp become WebAssembly exceptions ([C libraries](../../targets/wasm-target.md#c-libraries)), so a library that uses them adds `sjlj.c` as a unit.

Output goes to the main checkout's `target/` even from a worktree, and `jaic` looks there too. After switching revisions, run `build_native_libs.py --missing`: it rebuilds a library whose sources changed, so a worktree at another revision does not use another's build. `dev.py setup`, the stdlib runner and the upstream smoke do the same. `jaic` itself does not check.

## Where jaic looks

`jaic` searches `target/native-libs/<os>-<arch>/` when it resolves a library name, for foreign calls under `-interp` and when linking. `JAIC_NATIVE_LIBS` replaces that directory. Each folder it lists must exist. One that does not is an error before the program runs.

A build for another target links `lib<name>.a` from that target's own folder: `windows-x64-mingw`, `linux-arm64` and the like, and `wasm-wasm32` or `wasm-wasm64` for WebAssembly, by memory width. Nothing from the host's folder is linked into it.

The stb libraries in `target/production-bindings/native` (built by `tools/binding_providers/build_dependencies.py`) use the same `code` strings from the `libraries` of `sources.json`. Both directories export the same symbols, such as `jai_stbiw_free`.

## Not built here

Some libraries are the OS's or the user's to install, so they are not shipped: SDL2 on most platforms, libcurl, Vulkan, GL/EGL, Metal and Apple frameworks, X11, ALSA and Windows system libraries. wgpu-native is downloaded, not built (`tools/bindings/fetch_wgpu_native.py`, see [WebGPU](../../extensions/webgpu.md)).

One source is used by tests only and is never built or shipped: the `meow_hash` header that `stdlib/meow_hash/tests/native/c-check.cpp` includes. Fetch it before the portable check (`build_portable.py meow --verify-native`):

```sh
PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py --fetch meow_hash
```

They land in `target/native-libs/sources/<name>/<revision>/`. The checks call `source_dir(name)`, which stops with this command when the header is missing or its hash differs.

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

`tools/ci/check_native_libs.py` requires every `#library`, `#system_library` and `#foreign_library` name under `stdlib/` to be built or to carry a note. Notes of one name must agree. Files written by generators get their notes from the generator (`tools/native_libs/provided_libs.py`). Never add one by hand. The recipe for a `fetched`, `runtime` or `packaged` library is its entry in `RECIPES` there. `package_native_libs.py --dry-run` prints the commands.

The Windows crash provider (`tools/stdlib/build_platform_io_runtime.py`) writes its DLL and `.lib` static library (`--import-library` writes the DLL's import library as that `.lib` instead; MinGW cross builds need it), and `.exp` linker metadata under `stdlib/internal/runtime/crash-native/`. That directory ignores these generated outputs, so building the provider leaves the source checkout clean. Keep new provider output suffixes in its local `.gitignore`.
