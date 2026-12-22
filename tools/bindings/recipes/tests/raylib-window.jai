// Run by tools/bindings/recipe_tests.py for each tested version of the `raylib` recipe: a program
// that opens a window and draws. CI has no display, so it does so only when given an argument; the
// window and drawing functions are still linked.

#import "Basic";
#import "Extensions/Bindings/Raylib";

main :: () {
    if get_command_line_arguments().count > 1 {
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

    print("ok\n");
}
