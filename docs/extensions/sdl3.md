# SDL3

`#import "Extensions/SDL3"` binds the SDL3 desktop C API with C names. The older `SDL` (SDL2) module is unchanged. Targets are macOS, Linux and Windows on x64 and arm64. Licences are in `stdlib/Extensions/SDL3/`.

The SDL version is pinned in `tools/bindings/sdl3_gen.py`. The smoke tests check `SDL_GetVersion()` against it.

## Using the bindings

- Structs keep their field order and enums use the full C member names.
- Callbacks are `#c_call` and C strings are `*u8`. Variadics use `args: ..Any`.
- Event `.type` is a `u32` while `SDL_EventType` is an enum, so write `cast(u32) SDL_EVENT_USER`.
- Macros and inline helpers go through `JAI_SDL3_` wrappers built into the native library.
- Not bound: `va_list` procedures, preprocessor macros, `SDL_main` (`SDL_RunApp` is available), mobile, console and WebAssembly declarations, and `SDL3_test`. Vulkan has forward declarations only.

## Native libraries

Build the native library for a platform with:

```sh
PYTHONPATH=tools python3 tools/native/build_native_libs.py SDL3 --platform <platform>
```

`jaic` finds the static archive through `JAIC_NATIVE_LIBS` or `target/native-libs/<platform>`. `link-<os>.jai` names the OS libraries. `jaic -interp` loads the shared library by absolute path.

The build uses CMake (`tools/bindings/sdl3_native.py`). Windows builds need the Visual Studio C tools. Set `CMAKE_GENERATOR*` to choose a toolchain.

## How the bindings are generated

`tools/bindings/sdl3_gen.py` reads every declaration reached by `SDL.h`, `SDL_main.h` and `SDL_vulkan.h` for each target. It writes one declaration body per OS (`declarations-<os>.jai`). `<os>-<cpu>.jai` is a one-line shim that loads that body, so module loads and `contracts-<os>-<cpu>.jsonl` stay per profile. The generator fails if the architectures of one OS produce different bodies.

Clang computes constants and emits size, alignment and offset `#assert`s per target. The wrapper manifest is `tools/native/sdl3/macros.json`.

`coverage.json` holds one declaration per line. `tools/toolkit/coverage_json.py` writes it, shared with `tools/native_bindings/coverage.json`. Use `python3 -m json.tool` for an expanded view.

Layout tests in `tests/` follow the same split: `driven/layout-<os>.jai` and a POSIX or Windows C body (`c-layout-posix.h`, `c-layout-windows.h`), with a per-profile wrapper for each target.

## Changing it

- Upgrade SDL: change the source pin and hash, the generator's version checks, the wrapper manifest and the runtime version expectation together, then regenerate.
- Regenerate: run `PYTHONPATH=tools python3 tools/bindings/sdl3_native.py --platform macos-arm64`, then `PYTHONPATH=tools python3 tools/bindings/sdl3_gen.py --source target/sdl3/<unpacked source>`. `--check` fails on a stale file. Generated files are UTF-8 with LF only.
- New macro wrapper: add it to `macros.json` and regenerate.
- Tests: `PYTHONPATH=tools python3 tools/bindings/run_sdl3.py` and `python3 tools/run_tests.py -p 'test_sdl3*.py'`. CI's `sdl3` job builds the libraries per platform.
