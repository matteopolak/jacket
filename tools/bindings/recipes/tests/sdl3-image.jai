// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3-image` recipe. It writes images to
// memory and reads them back, so it needs no window.

#import "Basic";
#import "Extensions/Bindings/SDL3";
#import "Extensions/Bindings/SDL3_image";

WIDTH :: 4;
HEIGHT :: 3;
COLOR: u32 : 0xff33_6699; // Alpha, red, green, blue.

main :: () {
    version := IMG_Version();

    print("version %.%.%\n", version / 1_000_000, version / 1000 % 1000, version % 1000);

    surface := SDL_CreateSurface(WIDTH, HEIGHT, .ARGB8888);

    assert(surface != null);
    defer SDL_DestroySurface(surface);
    assert(SDL_FillSurfaceRect(surface, null, COLOR));

    // Lossless formats give the pixels back, JPEG and WebP the size.
    check(surface, "PNG", IMG_SavePNG_IO, exact = true);
    check(surface, "BMP", IMG_SaveBMP_IO, exact = true);
    check(surface, "TGA", IMG_SaveTGA_IO, exact = true);
    check(surface, "JPG", save_jpg, exact = false);
    check(surface, "WEBP", save_webp, exact = false);

    svg := "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"5\"><rect width=\"8\" height=\"5\" fill=\"red\"/></svg>";
    vector := IMG_Load_IO(SDL_IOFromConstMem(svg.data, xx svg.count), true);

    assert(vector != null, "%", to_string(SDL_GetError()));
    defer SDL_DestroySurface(vector);
    assert(vector.w == 8 && vector.h == 5);
    pixel(vector, 0xffff_0000);

    print("ok\n");
}

save_jpg :: (surface: *SDL_Surface, out: *SDL_IOStream, closeio: bool) -> bool #c_call {
    return IMG_SaveJPG_IO(surface, out, closeio, 90);
}

save_webp :: (surface: *SDL_Surface, out: *SDL_IOStream, closeio: bool) -> bool #c_call {
    return IMG_SaveWEBP_IO(surface, out, closeio, 100);
}

check :: (surface: *SDL_Surface, type: string, save: (*SDL_Surface, *SDL_IOStream, bool) -> bool #c_call, exact: bool) {
    stream := SDL_IOFromDynamicMem();

    defer SDL_CloseIO(stream);

    assert(save(surface, stream, false), "%: %", type, to_string(SDL_GetError()));
    assert(SDL_SeekIO(stream, 0, .SET) == 0);

    loaded := IMG_LoadTyped_IO(stream, false, temp_c_string(type));

    assert(loaded != null, "%: %", type, to_string(SDL_GetError()));
    defer SDL_DestroySurface(loaded);
    assert(loaded.w == WIDTH && loaded.h == HEIGHT);
    if exact pixel(loaded, COLOR);
}

// The last pixel of `surface`, whatever its format.
pixel :: (surface: *SDL_Surface, expected: u32) {
    converted := SDL_ConvertSurface(surface, .ARGB8888);

    assert(converted != null);
    defer SDL_DestroySurface(converted);

    row := cast(*u32) (cast(*u8) converted.pixels + (converted.h - 1) * converted.pitch);

    assert(row[converted.w - 1] == expected, "%", row[converted.w - 1]);
}
