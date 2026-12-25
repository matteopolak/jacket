// Run by tools/bindings/recipe_tests.py for each tested version of the `stb_image` recipe.

#import "Basic";
#import "Extensions/Bindings/Stb_Image";

main :: () {
    // A grey picture of 3 by 2 pixels, in the binary PGM format.
    picture := "P5 3 2 255\n\x01\x02\x03\xc8\xc9\xca";
    width, height, channels: s32;
    pixels := stbi_load_from_memory(picture.data, cast(s32) picture.count, *width, *height, *channels, 0);

    assert(pixels != null, "%", to_string(stbi_failure_reason()));
    assert(width == 3 && height == 2 && channels == 1, "% by %, % channels", width, height, channels);
    for u8.[1, 2, 3, 200, 201, 202] assert(pixels[it_index] == it, "pixel % is %", it_index, pixels[it_index]);

    stbi_image_free(pixels);

    // Bytes that are no picture are refused, with a reason.
    junk := "not a picture";

    assert(stbi_load_from_memory(junk.data, cast(s32) junk.count, *width, *height, *channels, 0) == null);
    assert(to_string(stbi_failure_reason()).count > 0);

    print("ok\n");
}
