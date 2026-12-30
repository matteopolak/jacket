# Raylib

jacket builds raylib for your project: add it, sync and import it.

```sh
jacket dep add raylib        # the default version, or raylib@=5.5, raylib@^5
jacket dep sync              # fetch and build what the programs import
```

A program that draws thirty frames of text:

```jai fragment
#import "Basic";
#import "Extensions/Bindings/Raylib";

main :: () {
    InitWindow(800, 450, "raylib");
    defer CloseWindow();
    SetTargetFPS(60);

    frames := 0;
    while !WindowShouldClose() && frames < 30 {
        BeginDrawing();
        ClearBackground(RAYWHITE);
        DrawText("Hello from Jai", 190, 200, 20, LIGHTGRAY);
        EndDrawing();
        frames += 1;
    }
    print("% frames\n", frames);
}
```

`jacket run` prints `30 frames`. The binding covers `raylib.h` and `rlgl.h` with C names, for macOS, Linux and Windows: windows, input, 2D and 3D drawing, text, images, models, shaders and audio. `jacket dep search raylib` lists the tested versions, and [C and C++ libraries](../tools/c-libraries.md) covers choosing one and the other libraries, raygui among them. raylib's zlib license is written beside the built module.

Procedures, structs, enum values and colour constants (`RAYWHITE`, `LIGHTGRAY`) keep raylib's names, enum values being plain integers, so `SetConfigFlags(FLAG_VSYNC_HINT | FLAG_MSAA_4X_HINT)` works as in C. C strings are `*u8` and literals convert to them. `raymath.h` and `rcamera.h` are header-only, with no symbols in the library, so they aren't bound; [Linear](linear.md) covers vector and matrix math. `TraceLogCallback` is `*void` since its C type takes a `va_list`, which Jai can't declare.

raylib is built with its bundled GLFW and OpenGL 3.3 by the system's C compiler. On Linux the build needs the X11 and OpenGL development files ([notes](../tools/c-libraries.md#notes-on-some-of-them)), and GLFW loads X11 and OpenGL when the program starts.
