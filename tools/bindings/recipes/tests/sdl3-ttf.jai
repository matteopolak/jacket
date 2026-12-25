// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3-ttf` recipe. It draws text with a
// bitmap font held in memory into surfaces, so it needs no window.

#import "Basic";
#import "Extensions/Bindings/SDL3";
#import "Extensions/Bindings/SDL3_ttf";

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

ROWS :: u8.[0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66];
WHITE :: SDL_Color.{ 255, 255, 255, 255 };

main :: () {
    version := TTF_Version();

    print("version %.%.%\n", version / 1_000_000, version / 1000 % 1000, version % 1000);
    assert(TTF_Init(), "%", to_string(SDL_GetError()));
    defer TTF_Quit();

    font := TTF_OpenFontIO(SDL_IOFromConstMem(FONT.data, xx FONT.count), true, 8);

    assert(font != null, "%", to_string(SDL_GetError()));
    defer TTF_CloseFont(font);
    assert(to_string(TTF_GetFontFamilyName(font)) == "Tiny");

    width, height: s32;

    assert(TTF_GetStringSize(font, "AAA", 3, *width, *height));
    assert(width == 24 && height == 8, "% by %", width, height);

    // Shaped by HarfBuzz and drawn by FreeType: the second letter's pixels are the font's.
    rendered := TTF_RenderText_Blended(font, "AA", 2, WHITE);

    assert(rendered != null, "%", to_string(SDL_GetError()));
    defer SDL_DestroySurface(rendered);
    check(rendered, 8);

    // The same through a text object, which keeps its layout.
    engine := TTF_CreateSurfaceTextEngine();

    assert(engine != null);
    defer TTF_DestroySurfaceTextEngine(engine);

    text := TTF_CreateText(engine, font, "AAA", 3);

    assert(text != null);
    defer TTF_DestroyText(text);
    assert(TTF_GetTextSize(text, *width, *height));
    assert(width == 24 && height == 8, "% by %", width, height);

    target := SDL_CreateSurface(24, 8, .ARGB8888);

    defer SDL_DestroySurface(target);
    assert(TTF_DrawSurfaceText(text, 0, 0, target));
    check(target, 16);

    color_glyph();
    print("ok\n");
}

// A glyph the font draws with SVG, as color emoji fonts do, in its own red.
color_glyph :: () {
    data := svg_font();
    font := TTF_OpenFontIO(SDL_IOFromConstMem(data.data, xx data.count), true, 16);

    assert(font != null, "%", to_string(SDL_GetError()));
    defer TTF_CloseFont(font);

    rendered := TTF_RenderText_Blended(font, "A", 1, WHITE);

    assert(rendered != null, "%", to_string(SDL_GetError()));
    defer SDL_DestroySurface(rendered);

    r, g, b, a: u8;

    assert(SDL_ReadSurfacePixel(rendered, rendered.w / 2, rendered.h / 2, *r, *g, *b, *a));
    assert(r == 255 && g == 0 && b == 0 && a == 255, "% % % %", r, g, b, a);
}

// The letter whose left edge is at `left` in `surface`.
check :: (surface: *SDL_Surface, left: int) {
    for row, y: ROWS {
        for x: 0..7 {
            r, g, b, a: u8;

            assert(SDL_ReadSurfacePixel(surface, xx (left + x), xx y, *r, *g, *b, *a));

            set := row & (0x80 >> x) != 0;

            assert((a != 0) == set, "pixel %, % has alpha %", x, y, a);
        }
    }
}

// TrueType's numbers are big-endian.
put16 :: (bytes: *[..] u8, value: int) {
    array_add(bytes, xx ((value >> 8) & 0xff));
    array_add(bytes, xx (value & 0xff));
}

put32 :: (bytes: *[..] u8, value: int) {
    put16(bytes, value >> 16);
    put16(bytes, value & 0xffff);
}

// A TrueType font whose one glyph has no outline, only an SVG document: a red square on an em of 1000 units,
// which every character maps to.
svg_font :: () -> [] u8 {
    svg_table, cmap, glyf, head, hhea, hmtx, loca, maxp: [..] u8;

    document := "<svg xmlns='http://www.w3.org/2000/svg'><g id='glyph1'><rect x='100' y='-800' width='800' height='1000' fill='#ff0000'/></g></svg>";

    put16(*svg_table, 0); // version
    put32(*svg_table, 10); // the document list is at this offset
    put32(*svg_table, 0);
    put16(*svg_table, 1); // one document,
    put16(*svg_table, 1); // for the glyphs
    put16(*svg_table, 1); // 1 to 1,
    put32(*svg_table, 14); // at this offset in the list
    put32(*svg_table, document.count);
    for document array_add(*svg_table, it);

    for 1..54 array_add(*head, 0);

    put_at(*head, 12, 0x5F0F); // the magic number's halves
    put_at(*head, 14, 0x3CF5);
    put_at(*head, 18, 1000); // units per em

    for 1..36 array_add(*hhea, 0);

    put_at(*hhea, 0, 1);
    put_at(*hhea, 4, 800); // ascent
    put_at(*hhea, 6, -200); // descent
    put_at(*hhea, 34, 2); // glyphs with their own advance

    for 1..2 {
        put16(*hmtx, 1000); // advance
        put16(*hmtx, 0); // left side bearing
    }

    put32(*maxp, 0x00005000); // version 0.5,
    put16(*maxp, 2); // two glyphs

    put16(*cmap, 0); // version
    put16(*cmap, 1); // one encoding:
    put16(*cmap, 3); // Windows,
    put16(*cmap, 1); // Unicode,
    put32(*cmap, 12); // at this offset
    put16(*cmap, 0); // format 0, a byte per character
    put16(*cmap, 262);
    put16(*cmap, 0);
    for 0..255 array_add(*cmap, 1);

    // Both glyphs are empty.
    for 1..3 put16(*loca, 0);

    put16(*glyf, 0);

    Font_Table :: struct {
        tag: string;
        bytes: [] u8;
    }

    tables := Font_Table.[
        .{ "SVG ", svg_table },
        .{ "cmap", cmap },
        .{ "glyf", glyf },
        .{ "head", head },
        .{ "hhea", hhea },
        .{ "hmtx", hmtx },
        .{ "loca", loca },
        .{ "maxp", maxp },
    ];

    font: [..] u8;

    put32(*font, 0x00010000);
    put16(*font, tables.count);
    for 1..3 put16(*font, 0);

    offset := 12 + 16 * tables.count;

    for table: tables {
        for cast([] u8) table.tag array_add(*font, it);

        put32(*font, 0); // checksum
        put32(*font, offset);
        put32(*font, table.bytes.count);
        offset += table.bytes.count;
    }

    for table: tables {
        for table.bytes array_add(*font, it);
    }

    return font;
}

put_at :: (bytes: *[..] u8, offset: int, value: int) {
    bytes.*[offset] = xx ((value >> 8) & 0xff);
    bytes.*[offset + 1] = xx (value & 0xff);
}
