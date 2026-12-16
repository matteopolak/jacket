// test: check_only skip_on(.ANDROID, .WASM, reason = "raylib is a native library for x64 and arm64")
#import "Extensions/Raylib";

// A program that opens a window and draws. CI has no display, so it is only checked.
main :: () {
    InitWindow(800, 450, "raylib");
    defer CloseWindow();
    SetTargetFPS(60);

    while !WindowShouldClose() {
        BeginDrawing();
        ClearBackground(RAYWHITE);
        DrawText("Hello from Jai", 190, 200, 20, LIGHTGRAY);
        DrawRectangle(10, 10, 100, 50, MAROON);
        EndDrawing();
    }
}

//= exit 0
