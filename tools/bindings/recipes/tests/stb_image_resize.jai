// Run by tools/bindings/recipe_tests.py for each tested version of the `stb_image_resize` recipe.

#import "Basic";
#import "Extensions/Bindings/Stb_Image_Resize";

main :: () {
    // A flat picture stays flat, and halving one that is half dark keeps both halves.
    flat, stripes: [64] u8;
    for *flat it.* = 100;
    for *stripes it.* = ifx it_index % 8 < 4 then cast(u8) 0 else 200;

    small: [16] u8;

    assert(stbir_resize_uint8(flat.data, 8, 8, 8, small.data, 4, 4, 4, 1) != 0);
    for small assert(it == 100, "pixel % is %", it_index, it);

    assert(stbir_resize_uint8(stripes.data, 8, 8, 8, small.data, 4, 4, 4, 1) != 0);
    assert(small[0] < 20 && small[3] > 180, "% and %", small[0], small[3]);

    print("ok\n");
}
