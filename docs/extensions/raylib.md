# Raylib

`#import "Extensions/Raylib"` binds raylib 6.2 with its C names: windows, input, 2D and 3D drawing, text, images, models, shaders and audio. The declarations of `raylib.h` and `rlgl.h` are in `stdlib/Extensions/Raylib/declarations.jai`. Targets are macOS, Linux and Windows on x64 and arm64. raylib's zlib license is in `stdlib/Extensions/Raylib/LICENSE.txt`.

```jai,no_run
#import "Extensions/Raylib";

main :: () {
    InitWindow(800, 450, "raylib");
    defer CloseWindow();
    SetTargetFPS(60);

    while !WindowShouldClose() {
        BeginDrawing();
        ClearBackground(RAYWHITE);
        DrawText("Hello from Jai", 190, 200, 20, LIGHTGRAY);
        EndDrawing();
    }
}
```

## Using the bindings

- Procedures, structs, enum values and the color constants (`RAYWHITE`, `LIGHTGRAY`, ...) keep raylib's names. Enum values are plain integers, so `SetConfigFlags(FLAG_VSYNC_HINT | FLAG_MSAA_4X_HINT)` works as in C.
- C strings are `*u8`; string literals convert to them directly.
- `raymath.h` and `rcamera.h` are header-only C code with no symbols in the library, so they are not bound. `Extensions/Linear` covers vector and matrix math.
- `TraceLogCallback` is declared as `*void`: its C type takes a `va_list`, which Jai cannot declare.

## Native library

`jaic` links a static `libraylib` built from the pinned source (`raylib` in `tools/native/native-libs.json`) with OpenGL 3.3 and the bundled GLFW. It finds the archive through `JAIC_NATIVE_LIBS` or `target/native-libs/<platform>`. Release archives ship it in `native-libs/`. Build it for the host with:

```sh
PYTHONPATH=tools python3 tools/native/build_native_libs.py raylib
```

On Linux the build needs the X11 development packages (`libx11-dev`, `libxrandr-dev`, `libxcursor-dev`, `libxi-dev`, `libxinerama-dev`); GLFW loads X11 and OpenGL when the program starts. `link-<os>.jai` names the system libraries and frameworks the archive needs.

## Regenerating

`declarations.jai` is generated with Bindings_Generator from the headers of the pinned release and is never edited by hand:

```sh
PYTHONPATH=tools python3 tools/bindings/native/generate.py --module Raylib
```

`--check` fails when the committed file is stale. The color constants are `#define RED CLITERAL(Color){ ... }` macros, which Bindings_Generator does not bind, so `tools/bindings/native/function_macros.py` writes them from the header. The structs have the same layout on every target, so one file serves all of them, and it carries size and offset `#assert`s.

## Changing it

- Upgrade raylib: change the `raylib` pin and hash in `tools/native/native-libs.json`, replace `LICENSE.txt` if it changed, regenerate, and update the version in `tests/headless.jai`.
- Tests: `tests/headless.jai` links the library and calls procedures that need no window. `tests/window-check.jai` opens a window and draws; CI has no display, so it is only type-checked.
