// Run by tools/bindings/recipe_tests.py for each tested version of the `stb` recipe.

#import "Basic";
#import "Extensions/Bindings/Stb";

// TrueType's numbers are big-endian.
put16 :: (bytes: *[..] u8, value: int) {
    array_add(bytes, xx ((value >> 8) & 0xff));
    array_add(bytes, xx (value & 0xff));
}

put32 :: (bytes: *[..] u8, value: int) {
    put16(bytes, value >> 16);
    put16(bytes, value & 0xffff);
}

// A font with one glyph, a square from (100, 0) to (900, 800) on an em of 1000 units, which every character
// maps to.
square_font :: () -> [] u8 {
    head, hhea, hmtx, cmap, loca, glyf: [..] u8;

    for 1..54 array_add(*head, 0);

    head[18] = 1000 >> 8;
    head[19] = 1000 & 0xff;

    for 1..36 array_add(*hhea, 0);

    hhea[4] = 800 >> 8; // ascent
    hhea[5] = 800 & 0xff;
    hhea[6] = cast(u8) (-200 >> 8 & 0xff); // descent
    hhea[7] = cast(u8) (-200 & 0xff);
    hhea[35] = 2; // glyphs with their own advance

    for 1..2 {
        put16(*hmtx, 1000); // advance
        put16(*hmtx, 100); // left side bearing
    }

    put16(*cmap, 0); // version
    put16(*cmap, 1); // one encoding:
    put16(*cmap, 3); // Windows,
    put16(*cmap, 1); // Unicode,
    put32(*cmap, 12); // at this offset
    put16(*cmap, 0); // format 0, a byte per character
    put16(*cmap, 262);
    put16(*cmap, 0);
    for 0..255 array_add(*cmap, 1);

    put16(*glyf, 1); // one contour
    for int.[100, 0, 900, 800] put16(*glyf, it);

    put16(*glyf, 3); // its last point
    put16(*glyf, 0); // no instructions
    for 1..4 array_add(*glyf, 1); // on the curve, 16-bit steps
    for int.[100, 800, 0, -800] put16(*glyf, it);
    for int.[0, 0, 800, 0] put16(*glyf, it);

    // Glyph 0 is empty; offsets are halved.
    put16(*loca, 0);
    put16(*loca, 0);
    put16(*loca, glyf.count / 2);

    Font_Table :: struct {
        tag: string;
        bytes: [] u8;
    }

    tables := Font_Table.[
        .{ "cmap", cmap },
        .{ "glyf", glyf },
        .{ "head", head },
        .{ "hhea", hhea },
        .{ "hmtx", hmtx },
        .{ "loca", loca },
    ];

    font: [..] u8;

    put32(*font, 0x00010000);
    put16(*font, tables.count);
    for 1..3 put16(*font, 0);

    offset := 12 + 16 * tables.count;

    for table: tables {
        for cast([] u8) table.tag array_add(*font, it);

        put32(*font, 0); // checksum, which stb_truetype does not read
        put32(*font, offset);
        put32(*font, table.bytes.count);
        offset += table.bytes.count;
    }

    for table: tables {
        for table.bytes array_add(*font, it);
    }

    return font;
}

truetype :: () {
    data := square_font();
    font: stbtt_fontinfo;

    assert(stbtt_InitFont(*font, data.data, 0) != 0);

    advance, bearing: s32;

    stbtt_GetCodepointHMetrics(*font, #char "A", *advance, *bearing);
    assert(advance == 1000 && bearing == 100);

    // 100 pixels from the descent to the ascent is a tenth of a pixel a unit: the square is 80 by 80.
    scale := stbtt_ScaleForPixelHeight(*font, 100);
    width, height, x, y: s32;
    bitmap := stbtt_GetCodepointBitmap(*font, scale, scale, #char "A", *width, *height, *x, *y);

    assert(width == 80 && height == 80, "% by %", width, height);
    assert(x == 10 && y == -80);
    assert(bitmap[40 * 80 + 40] == 255);
    stbtt_FreeBitmap(bitmap, null);
}

rect_pack :: () {
    nodes: [64] stbrp_node;
    packer: stbrp_context;

    stbrp_init_target(*packer, 64, 64, nodes.data, nodes.count);

    rects: [4] stbrp_rect;

    for *rects {
        it.id = xx it_index;
        it.w = 32;
        it.h = 32;
    }

    // Four squares fill the target, each in its own quarter.
    assert(stbrp_pack_rects(*packer, rects.data, rects.count) == 1);

    quarters: u32;

    for rects {
        assert(it.was_packed != 0);
        quarters |= 1 << (it.x / 32 + 2 * (it.y / 32));
    }

    assert(quarters == 0b1111);
}

noise :: () {
    // Perlin noise is zero on the lattice and not between.
    assert(stb_perlin_noise3(3, 4, 5, 0, 0, 0) == 0);
    assert(stb_perlin_noise3(0.5, 0.25, 0.75, 0, 0, 0) != 0);
}

dxt :: () {
    // A block of one red: both of its 5-6-5 end colors are that red.
    pixels: [64] u8;

    for 0..15 {
        pixels[it * 4] = 255;
        pixels[it * 4 + 3] = 255;
    }

    block: [8] u8;

    stb_compress_dxt_block(block.data, pixels.data, 0, STB_DXT_HIGHQUAL);
    first := block[0] + 256 * cast(u16) block[1];
    second := block[2] + 256 * cast(u16) block[3];

    assert(first == 0xf800 || second == 0xf800, "% %", first, second);
}

lexer :: () {
    text := "width += 42;";
    storage: [128] u8;
    state: stb_lexer;

    // The library parses numbers with `strtod`, so it reads to a zero byte and takes no end.
    stb_c_lexer_init(*state, text.data, null, storage.data, storage.count);

    assert(stb_c_lexer_get_token(*state) != 0);
    assert(state.token == xx CLEX.id && to_string(state._string) == "width");
    assert(stb_c_lexer_get_token(*state) != 0);
    assert(state.token == xx CLEX.pluseq);
    assert(stb_c_lexer_get_token(*state) != 0);
    assert(state.token == xx CLEX.intlit && state.int_number == 42);
}

include :: () {
    error: [256] u8;
    result := stb_include_string("a\n#inject\nb\n", "x\n", "", "test", *error);

    assert(result != null, "%", to_string(error.data));
    defer stb_include_free(result);
    assert(find_index_from_left(to_string(result), "x\n") > 0);
}

wave :: () {
    hexwave_init(32, 16, null);
    defer hexwave_shutdown(null);

    // A saw wave: every sample is within its range and they are not all the same.
    hex: HexWave;

    hexwave_create(*hex, 1, 0, 0, 0);
    samples: [256] float32;

    hexwave_generate_samples(samples.data, samples.count, *hex, 0.01);

    low, high: float32;

    for samples {
        low = min(low, it);
        high = max(high, it);
    }

    assert(high > 0.5 && low < -0.5 && high < 1.5 && low > -1.5, "% %", low, high);
}

// Text as quads of four 16-byte vertices.
easy_font :: () {
    vertices: [4096] u8;
    red := u8.[255, 0, 0, 255];
    text := "Hi\0";

    assert(stb_easy_font_width(text.data) > 0);
    assert(stb_easy_font_height(text.data) == 12);

    quads := stb_easy_font_print(0, 0, text.data, *red, vertices.data, vertices.count);

    assert(quads > 0 && quads * 64 <= vertices.count, "% quads", quads);
    assert(vertices[12] == 255 && vertices[13] == 0);
}

// A template image of tiles with one edge color, cut back into a tileset which then fills a map.
wang_tiles :: () {
    config: stbhw_config;
    config.short_side_len = 8;
    config.num_vary_x = 1;
    config.num_vary_y = 1;

    for 0..config.num_color.count - 1 config.num_color[it] = 1;

    width, height: s32;

    stbhw_get_template_size(*config, *width, *height);
    assert(width > 0 && height > 0);

    template := NewArray(width * height * 3, u8);

    defer array_free(template);

    assert(stbhw_make_template(*config, template.data, width, height, width * 3) != 0);

    tiles: stbhw_tileset;

    assert(stbhw_build_tileset_from_image(*tiles, template.data, width * 3, width, height) != 0);
    defer stbhw_free_tileset(*tiles);
    assert(tiles.num_h_tiles > 0 && tiles.num_v_tiles > 0);

    map: [64 * 64 * 3] u8;

    assert(stbhw_generate_image(*tiles, null, map.data, 64 * 3, 64, 64) != 0);
}

main :: () {
    truetype();
    rect_pack();
    noise();
    dxt();
    assert(stb_div_eucl(-7, 2) == -4 && stb_mod_eucl(-7, 2) == 1);
    lexer();
    include();
    wave();
    easy_font();
    wang_tiles();
    print("ok\n");
}

#import "String";
