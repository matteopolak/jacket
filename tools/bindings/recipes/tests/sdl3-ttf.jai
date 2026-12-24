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

    print("ok\n");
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
