// Bindings to raylib 6.2, a small library for windows, 2D and 3D drawing, input and audio, on macOS, Linux
// and Windows (x64 and arm64). The names are raylib's C names; raylib's own documentation and its
// cheatsheet describe each procedure. raylib's copyright and zlib license are in `LICENSE.txt`;
// `docs/extensions/raylib.md` covers regenerating `declarations.jai`.
//
// ```jai,no_run
// #import "Extensions/Raylib";
//
// InitWindow(800, 450, "raylib");
// SetTargetFPS(60);
// while !WindowShouldClose() {
//     BeginDrawing();
//     ClearBackground(RAYWHITE);
//     DrawText("Hello from Jai", 190, 200, 20, LIGHTGRAY);
//     EndDrawing();
// }
// CloseWindow();
// ```

// test: skip_on(.WASM, .ANDROID, reason = "raylib is a native library for x64 and arm64, nor an Android one")

#assert(CPU == .X64 || CPU == .ARM64, "Raylib supports x64 and arm64 release targets");
#assert(size_of(*void) == 8, "Raylib release bindings require 64-bit pointers");

#if OS == .MACOS {
    #load "link-macos.jai";
} else #if OS == .LINUX {
    #load "link-linux.jai";
} else #if OS == .WINDOWS {
    #load "link-windows.jai";
} else {
    #assert(false, "Extensions/Raylib supports macOS, Linux and Windows x64/arm64");
}

#load "declarations.jai";
