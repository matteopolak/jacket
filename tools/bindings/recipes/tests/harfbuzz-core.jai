// The module without `hb-ft.h` shapes text without FreeType.

#import "Basic";
#import "Extensions/Bindings/HarfBuzz/Core";

main :: () {
    buffer := hb_buffer_create();

    hb_buffer_add_utf8(buffer, "abc", 3, 0, 3);
    assert(hb_buffer_get_length(buffer) == 3);
    hb_buffer_destroy(buffer);

    print("ok\n");
}

// Ours: checks our own recipes
