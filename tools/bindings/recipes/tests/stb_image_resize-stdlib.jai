// The standard library's `stb_image_resize` is the version the project adds, not the default one.

#import "Basic";
#import "stb_image_resize";

main :: () {
    // Halving a flat picture of floats keeps it flat.
    flat: [16] float;
    for *flat it.* = 0.5;

    small: [4] float;

    assert(stbir_resize_float(flat.data, 4, 4, 16, small.data, 2, 2, 8, 1) != 0);
    for small assert(it > 0.499 && it < 0.501, "pixel % is %", it_index, it);

    print("ok\n");
}

// Ours: checks our own recipes
