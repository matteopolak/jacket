// Run by tools/bindings/recipe_tests.py for each tested version of the `stb_image_write` recipe.

#import "Basic";
#import "Extensions/Bindings/Stb_Image_Write";

collect :: (user: *void, data: *void, size: s32) #c_call {
    file := cast(*[..] u8) user;
    base_context: #Context;

    push_context base_context {
        for 0..size - 1 array_add(file, (cast(*u8) data)[it]);
    }
}

main :: () {
    pixels := u8.[1, 2, 3, 4, 5, 6];
    file: [..] u8;

    // A TGA file without compression: an 18 byte header, then the pixels, blue first.
    stbi_write_tga_with_rle = 0;
    assert(stbi_write_tga_to_func(collect, *file, 2, 1, 3, pixels.data) != 0);
    assert(file.count == 18 + pixels.count, "% bytes", file.count);
    assert(file[12] == 2 && file[14] == 1, "% by %", file[12], file[14]);
    for u8.[3, 2, 1, 6, 5, 4] assert(file[18 + it_index] == it, "byte % is %", it_index, file[18 + it_index]);

    file.count = 0;
    assert(stbi_write_png_to_func(collect, *file, 2, 1, 3, pixels.data, 6) != 0);
    assert(string.{ 3, file.data + 1 } == "PNG");

    print("ok\n");
}
