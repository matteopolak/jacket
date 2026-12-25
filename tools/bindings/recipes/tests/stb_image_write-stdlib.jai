// The standard library's `stb_image_write` is the version the project adds, not the default one.

#import "Basic";
#import "stb_image_write";

count_bytes :: (user: *void, data: *void, size: s32) #c_call {
    (cast(*s32) user).* += size;
}

main :: () {
    pixels := u8.[1, 2, 3, 4, 5, 6];
    written: s32;

    // A BMP file: 54 bytes of headers, then rows of four byte units.
    assert(stbi_write_bmp_to_func(count_bytes, *written, 2, 1, 3, pixels.data) != 0);
    assert(written == 54 + 8, "% bytes", written);
    print("ok\n");
}

// Ours: checks our own recipes
