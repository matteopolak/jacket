// Run by tools/bindings/recipe_tests.py for each tested version of the `harfbuzz` recipe.

#import "Basic";
#import "Extensions/Bindings/HarfBuzz";

main :: () {
    print("version %\n", to_string(hb_version_string()));
    assert(to_string(hb_version_string()) == HB_VERSION_STRING);

    // Shapes with the empty font: each letter is a glyph of its own, in order.
    text := "jacket";
    buffer := hb_buffer_create();

    hb_buffer_add_utf8(buffer, text.data, xx text.count, 0, xx text.count);
    hb_buffer_guess_segment_properties(buffer);
    assert(hb_buffer_get_direction(buffer) == .LTR);
    hb_shape(hb_font_get_empty(), buffer, null, 0);

    count: u32;
    glyphs := hb_buffer_get_glyph_infos(buffer, *count);

    assert(count == text.count, "% glyphs", count);
    for 0..text.count - 1 assert(glyphs[it].cluster == it);

    hb_buffer_destroy(buffer);

    print("ok\n");
}
