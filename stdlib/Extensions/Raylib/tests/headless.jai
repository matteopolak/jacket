// test: skip_on(.ANDROID, .WASM, reason = "raylib is a native library for x64 and arm64")
#import "Basic";
#import "Extensions/Raylib";

// Calls that need no window: they link libraylib and check its version, colours and CPU-side images.
main :: () {
    assert(RAYLIB_VERSION_MAJOR == 6 && RAYLIB_VERSION_MINOR == 2);

    color := GetColor(0xFF8000FF);

    assert(color.r == 255 && color.g == 128 && color.b == 0 && color.a == 255);
    assert(ColorToInt(RAYWHITE) == 0xF5F5F5FF);

    assert(CheckCollisionRecs(Rectangle.{ 0, 0, 10, 10 }, Rectangle.{ 5, 5, 10, 10 }));
    assert(!CheckCollisionRecs(Rectangle.{ 0, 0, 10, 10 }, Rectangle.{ 20, 20, 5, 5 }));

    image := GenImageColor(4, 3, BLUE);

    defer UnloadImage(image);
    assert(image.width == 4 && image.height == 3);
    pixel := GetImageColor(image, 2, 1);

    assert(pixel.r == BLUE.r && pixel.g == BLUE.g && pixel.b == BLUE.b && pixel.a == BLUE.a);

    assert(size_of(Color) == 4 && size_of(Vector3) == 12 && size_of(Rectangle) == 16);
}

//= exit 0
