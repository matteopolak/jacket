// test: skip_on(.WASM, mode = .INTERP, reason = "the wasm interpreter runs no C library, and FreeType is one")
// A font loaded from bytes in memory, measured and rasterized into the atlas. The font is a BDF file
// written out below (a single 8x8 letter A), so the test needs no font file and runs on every target,
// WebAssembly included.
#import "Basic";
#import "Extensions/Font";
#import "Extensions/Testing";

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

a_font_from_memory_measures_and_draws_its_glyph :: () {
    text: Text_System;

    defer free(*text);

    font, ok := load_font_data(*text, copy_string(FONT), "Tiny"); // the text system takes the copy

    expect(ok);

    style := Text_Style.{ font = font, size = 8 };

    expect_equal(glyph_advance(*text, #char "A", style), 8.0);
    expect_equal(text_width(*text, "AA", style), 16.0);

    run := shaped_run(*text, "A", style);

    expect_equal(run.glyphs.count, 1);

    glyph := run.glyphs[0].glyph;

    expect(glyph.visible);
    expect_equal(glyph.width, 8.0);
    expect_equal(glyph.height, 8.0);

    // The glyph's pixels are in the atlas: the letter's crossbar row is fully lit.
    x := cast(int) (glyph.u0 * text.atlas.width);
    y := cast(int) (glyph.v0 * text.atlas.height) + 4;
    lit := 0;

    for 0..7 if text.atlas.pixels[y * text.atlas.width + x + it] > 128 lit += 1;

    expect_equal(lit, 6); // 0x7E: the middle six pixels
} @test

// Ours: a glyph that no atlas row can hold must not be written past the atlas.
a_glyph_larger_than_the_atlas_is_not_drawn :: () {
    for size: int.[4, 9] {
        text: Text_System;

        defer free(*text);
        text.atlas.width = size;
        text.atlas.height = 17 - size; // too narrow, then too short

        font, ok := load_font_data(*text, copy_string(FONT), "Tiny");

        require(ok);

        lines: s64;
        previous, data := context.logger, context.logger_data;

        context.logger = (message: string, data: *void, info: Log_Info) {
            (cast(*s64) data).* += 1;
        };

        context.logger_data = *lines;

        run := shaped_run(*text, "A", .{ font = font, size = 8 });

        shaped_run(*text, "A", .{ font = font, size = 9 });

        context.logger, context.logger_data = previous, data;

        // Said once, however many such glyphs follow.
        expect_equal(lines, 1);

        expect_equal(run.width, 8.0);
        expect_equal(run.glyphs.count, 0);
        expect(!text.atlas.full, "clearing the atlas would not make room");
    }
} @test

// Ours: a role that was set keeps its font when the other role, still unset, is measured.
setting_only_the_code_font_keeps_it :: () {
    text: Text_System;

    defer free(*text);

    font, ok := load_font_data(*text, copy_string(FONT), "Tiny");

    require(ok);
    set_default_font(*text, .MONO, font);

    // `.SANS` has no font yet, so it draws with the one there is.
    expect_equal(text_width(*text, "AA", .{ size = 8 }), 16.0);
    expect_equal(text_width(*text, "AA", .{ font = .MONO, size = 8 }), 16.0);
} @test

// Ours: a negative face index names no face, though FreeType opens a handle for one to count faces.
a_negative_face_index_is_refused :: () {
    text: Text_System;

    defer free(*text);

    _, ok := load_font_data(*text, copy_string(FONT), "Tiny", -1);

    expect(!ok);
    expect_equal(text.fonts.count, 0);
} @test

bytes_that_are_not_a_font_are_refused :: () {
    text: Text_System;

    defer free(*text);

    _, ok := load_font_data(*text, copy_string("not a font"), "garbage");

    expect(!ok);
} @test
