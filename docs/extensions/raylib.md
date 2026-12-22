# Raylib

jacket builds raylib for your project. Add it, then import it:

```sh
jacket dep add raylib        # the default version
jacket dep add raylib@=5.5   # one version
jacket dep add raylib@^5     # the newest 5
jacket dep sync              # fetch and build what the programs import
```

The binding is of `raylib.h` and `rlgl.h`, with C names, for macOS, Linux and Windows: windows, input, 2D and 3D drawing, text, images, models, shaders and audio. `jacket dep search raylib` lists the tested versions; [library dependencies](../tools/dependencies.md#libraries-jacket-builds) covers version ranges and updates. raylib's zlib license is written beside the built module.

```jai,ignore
#import "Extensions/Bindings/Raylib";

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

## Building

raylib is built with its bundled GLFW and OpenGL 3.3, by the C compiler of the system. On Linux the build needs the X11 and OpenGL development files ([library recipes](../tools/recipes.md)); GLFW loads X11 and OpenGL when the program starts.
