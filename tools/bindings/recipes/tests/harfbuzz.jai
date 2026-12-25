// Run by tools/bindings/recipe_tests.py for each tested version of the `harfbuzz` recipe.

#import "Basic";
#import "Extensions/Bindings/FreeType";
#import "Extensions/Bindings/HarfBuzz";

// One glyph, 'A', as eight rows of eight pixels.
FONT :: #string BDF
STARTFONT 2.1
FONT -test-Tiny-Medium-R-Normal--8-80-75-75-C-80-ISO10646-1
SIZE 8 75 75
FONTBOUNDINGBOX 8 8 0 0
STARTPROPERTIES 4
FAMILY_NAME "Tiny"
FONT_ASCENT 8
FONT_DESCENT 0
DEFAULT_CHAR 65
ENDPROPERTIES
CHARS 1
STARTCHAR A
ENCODING 65
SWIDTH 1000 0
DWIDTH 8 0
BBX 8 8 0 0
BITMAP
18
3C
66
66
7E
66
66
66
ENDCHAR
ENDFONT
BDF;

main :: () {
    print("version %\n", to_string(hb_version_string()));
    assert(to_string(hb_version_string()) == HB_VERSION_STRING);

    // Shapes with the empty font: each letter is a glyph of its own, in order.
    text := "jacket";
    buffer := hb_buffer_create();

    hb_buffer_add_utf8(buffer, text.data, cast(s32) text.count, 0, cast(s32) text.count);
    hb_buffer_guess_segment_properties(buffer);
    assert(hb_buffer_get_direction(buffer) == .LTR);
    hb_shape(hb_font_get_empty(), buffer, null, 0);

    count: u32;
    glyphs := hb_buffer_get_glyph_infos(buffer, *count);

    assert(count == text.count, "% glyphs", count);
    for 0..text.count - 1 assert(glyphs[it].cluster == it);

    hb_buffer_destroy(buffer);
    shape_with_freetype();

    print("ok\n");
}

// A font that FreeType opened gives HarfBuzz its glyphs and advances.
shape_with_freetype :: () {
    library: FT_Library;

    assert(FT_Init_FreeType(*library) == 0);
    defer FT_Done_FreeType(library);

    face: FT_Face;

    assert(FT_New_Memory_Face(library, FONT.data, cast(FT_Long) FONT.count, 0, *face) == 0);
    defer FT_Done_Face(face);
    assert(FT_Set_Pixel_Sizes(face, 0, 8) == 0);

    font := hb_ft_font_create(face, null);

    defer hb_font_destroy(font);

    buffer := hb_buffer_create();

    defer hb_buffer_destroy(buffer);
    hb_buffer_add_utf8(buffer, "AA", 2, 0, 2);
    hb_buffer_guess_segment_properties(buffer);
    hb_shape(font, buffer, null, 0);

    count: u32;
    positions := hb_buffer_get_glyph_positions(buffer, *count);

    // An advance of 8 pixels, in 64ths.
    assert(count == 2 && positions[0].x_advance == 8 * 64, "%, %", count, positions[0].x_advance);
}
