// Run by tools/bindings/recipe_tests.py for each tested version of the `raylib` recipe. It opens
// no window, so it runs on a machine without a display.

#import "Basic";
#import "Extensions/Bindings/Raylib";

main :: () {
    print("version %\n", RAYLIB_VERSION);

    assert(TextLength("raylib") == 6);
    // A record passed by value, and one that a macro of the header defines.
    assert(CheckCollisionRecs(.{ 0, 0, 10, 10 }, .{ 5, 5, 10, 10 }));
    assert(!CheckCollisionRecs(.{ 0, 0, 10, 10 }, .{ 20, 20, 10, 10 }));
    // 0xE62937FF, the bytes red, green, blue and alpha.
    assert(ColorToInt(RED) == -433506305);

    image := GenImageColor(4, 3, BLUE);

    defer UnloadImage(image);

    assert(image.width == 4 && image.height == 3);
    pixel := GetImageColor(image, 2, 1);

    assert(pixel.r == BLUE.r && pixel.g == BLUE.g && pixel.b == BLUE.b && pixel.a == BLUE.a);
    assert(size_of(Color) == 4 && size_of(Vector3) == 12 && size_of(Rectangle) == 16);

    print("ok\n");
}
