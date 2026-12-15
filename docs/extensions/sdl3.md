# SDL3

`#import "Extensions/SDL3"` binds the SDL3 desktop C API with C names. The older `SDL` (SDL2) module is unchanged. Targets are macOS, Linux and Windows on x64 and arm64. Licences are in `stdlib/Extensions/SDL3/`. The SDL version is pinned as `sdl3` in `tools/native/native-libs.json`, and the smoke tests check `SDL_GetVersion()` against it.

## Using the bindings

- Structs keep their field order and enums use the full C member names. Callbacks are `#c_call`, C strings are `*u8` and variadics use `args: ..Any`.
- Event `.type` is a `u32` while `SDL_EventType` is an enum, so write `cast(u32) SDL_EVENT_USER`.
- Macros and `static inline` helpers go through `JAI_SDL3_` wrappers built into the native library, and are written under the macro's or helper's own name. `SDL_INIT_INTERFACE` is a Jai procedure that takes any SDL interface structure.
- A name that is a Jai keyword gets an underscore in front: the `remove` member of `SDL_StorageInterface` is `_remove`.
- Not bound: `va_list` procedures, preprocessor macros, `SDL_main` (`SDL_RunApp` is available), mobile, console and WebAssembly declarations, and `SDL3_test`. Vulkan has forward declarations only.

## Native libraries

Build the native library for a platform with:

```sh
PYTHONPATH=tools python3 tools/native/build_native_libs.py SDL3 --platform <platform>
```

`jaic` finds the static archive through `JAIC_NATIVE_LIBS` or `target/native-libs/<platform>`. `link-<os>.jai` names the OS libraries. `jaic -interp` loads the shared library by absolute path. The build uses CMake (`tools/bindings/sdl3_native.py`); Windows needs the Visual Studio C tools. Set `CMAKE_GENERATOR*` to choose a toolchain.

## How the bindings are generated

`Bindings_Generator` writes `declarations.jai` from the pinned headers, like every other C library binding ([C library bindings](../tools/native-bindings.md)); the module has no declaration of its own. `SDL.h`, `SDL_main.h` and `SDL_vulkan.h` are read once for each OS, with the macOS SDK on a Mac, the Debian sysroot for Linux and the MinGW-w64 headers for Windows, and the three readings are written as one file: what they share once, and `#if OS == .X` blocks where they differ (`wchar_t` is 16 bits on Windows, `SDL_PLATFORM_*`, the Linux thread priority calls). x64 and arm64 read alike, so a file serves both; the layout checks below prove it on all six platforms.

- `declarations.jai` also holds a `#assert` for the size and alignment of every record and the offset of each member. The Jai compiler checks them whenever a program imports the module.
- `tools/native/sdl3/inline.c` holds the `JAI_SDL3_` wrapper of each function the headers define `static inline` (`SDL_PointInRect`), which `Bindings_Generator` writes for `static_wrapper_prefix` and binds to. `tools/native/sdl3/macros.c` holds the wrappers of the function-like macros (`SDL_BUTTON_MASK`, `SDL_CreateThread`) and is the one file written by hand: the generator reads it as a header for their types. SDL's library is built with both.
- Not bound: a function with a `va_list` parameter, `SDL_main`, and the printf format macros (`SDL_PRIs32`, `SDL_PRILLd`), which write their value through the system's `<inttypes.h>` or a macro and a string.

## Checking the layouts

Nothing derived is committed. `sdl3_native.py` writes the `#assert`s of `declarations.jai` that apply to the platform it builds as C `_Static_assert`s (`tools/bindings/sdl3_layout.py`) and compiles them into the smoke program, so the C compiler of each platform (MSVC on Windows) checks the layout that clang computed. `run_sdl3.py` checks that the built library exports every symbol the bindings name for that platform, and that the installed headers are the pinned source's. The CI `sdl3` job runs both on all six platforms.

## Changing it

- Upgrade SDL: change the `sdl3` pin in `tools/native/native-libs.json`, the version the smoke tests expect (`run_sdl3.py`) and any macro wrapper in `macros.c` the new headers need, then regenerate.
- Regenerate, on a Mac with `mingw-w64` and the staged LLVM (see [C library bindings](../tools/native-bindings.md)): `PYTHONPATH=tools python3 tools/bindings/native/generate.py --module SDL3`. It writes `declarations.jai`, `tools/native/sdl3/inline.c`, `NOTICES.txt` (the licence comment each header starts with) and `THIRD-PARTY-NOTICES.txt` (those of the library's own sources). `--check` fails on a stale file.
- New macro wrapper: add it to `macros.c` and regenerate.
- Tests: `PYTHONPATH=tools python3 tools/bindings/run_sdl3.py` and `python3 tools/run_tests.py -p 'test_sdl*.py'`. CI's `sdl3` job builds the libraries per platform.
