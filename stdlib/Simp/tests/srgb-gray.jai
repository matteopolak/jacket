// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Window_Creation makes no windows on Android, iOS or wasm") serial
// Ours: grayscale bitmaps load as sRGB textures, as color ones do, and keep their channels
#import "Basic";
#import "Window_Creation";
#import "Simp";

main :: () {
    window := create_window(100, 100, "sRGB gray");

    set_render_target(window);

    // A binary PGM file of one gray pixel.
    file := "P5 1 1 255\n\x80";
    texture: Texture;

    assert(texture_load_from_memory(*texture, cast([] u8) file, srgb = true), "a gray image did not load as sRGB");
    assert(texture.format == .R8);
    bitmap: Bitmap;

    bitmap_alloc(*bitmap, 2, 2, .RG8);
    defer deinit(*bitmap);
    bitmap.flags |= .IS_SRGB;
    two: Texture;

    assert(texture_load_from_bitmap(*two, *bitmap), "a gray and alpha image did not load as sRGB");
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
