// test: skip_on(.WASM, mode = .INTERP, reason = "the wasm interpreter runs no C library, and FreeType is one")
// Ours: glyphs are rasterized at the device pixel size with anti-aliased coverage, and a glyph placed between two
// pixels comes from a bitmap shifted by that fraction.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/System";
    #import "Extensions/Testing";
    #import "Extensions/Font";
    #import "Math";

    load_test_font :: (text: *Text_System) {
        path := environment_variable("JAIC_TEST_FONT_PATH");
        if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

        font, ok := load_font(text, path);

        expect(ok, "the test font loads");
        set_default_font(text, .SANS, font);
    }

    // The glyph a one-letter string shapes to, at `size` points.
    glyph_of :: (text: *Text_System, letter: string, size: float) -> Glyph {
        run := shaped_run(text, letter, .{ size = size });

        expect_equal(run.glyphs.count, 1);

        return run.glyphs[0].glyph;
    }

    // The coverage bytes of a glyph in the atlas, row by row.
    coverage_of :: (text: *Text_System, glyph: Glyph) -> [] u8, int, int {
        x := cast(int) (glyph.u0 * text.atlas.width + 0.5);
        y := cast(int) (glyph.v0 * text.atlas.height + 0.5);
        w := cast(int) glyph.width;
        h := cast(int) glyph.height;

        bytes: [..] u8;
        bytes.allocator = temp;

        for row: 0..h - 1 {
            for column: 0..w - 1 array_add(*bytes, text.atlas.pixels[(y + row) * text.atlas.width + x + column]);
        }

        return bytes, w, h;
    }

    // Where the left edge of a stem wider than one pixel starts in row `row`, in pixels from the pen: the first
    // covered pixel is covered from the edge to its right side, so its coverage says where the edge is.
    stem_start :: (text: *Text_System, glyph: Glyph, row: int) -> float {
        bytes, w, h := coverage_of(text, glyph);

        for column: 0..w - 1 {
            value := bytes[row * w + column];
            if value > 0 return glyph.left + column + 1 - value / 255.0;
        }

        return 0;
    }

    // The amount of ink in a glyph, in pixels covered.
    ink_of :: (text: *Text_System, glyph: Glyph) -> float {
        bytes := coverage_of(text, glyph);
        sum := 0.0;

        for bytes sum += it;

        return sum / 255.0;
    }

    glyphs_have_anti_aliased_coverage :: () {
        text: Text_System;

        defer free(*text);
        load_test_font(*text);

        glyph := glyph_of(*text, "o", 14);
        bytes, w, h := coverage_of(*text, glyph);

        expect(glyph.visible && w > 0 && h > 0);

        edge := 0;
        full := 0;

        for bytes {
            if it > 0 && it < 255 edge += 1;
            if it == 255 full += 1;
        }

        // A coverage bitmap has every grey between none and full along the outline, not just black and white.
        expect(edge > full / 2, "the outline has partial coverage");
        expect(full > 0, "the stems are fully covered");
    } @test @needs(.TEST_FONT)

    glyphs_are_rasterized_at_the_device_scale :: () {
        text: Text_System;

        defer free(*text);
        load_test_font(*text);

        one := glyph_of(*text, "H", 16);

        set_scale(*text, 2);

        two := glyph_of(*text, "H", 16);

        expect_equal(one.pixels, 16);
        expect_equal(two.pixels, 32);
        expect(abs(two.height - 2 * one.height) <= 2, "the bitmap has twice the pixels, not a scaled copy");
        expect(abs(two.width - 2 * one.width) <= 2);

        device_height := font_metrics(*text, .SANS, 16).line_height * 2;

        expect(abs(device_height - cast(float) cast(int) (device_height + 0.5)) < 0.001, "line heights are whole device pixels");
    } @test @needs(.TEST_FONT)

    shifted_glyphs_move_by_the_fraction :: () {
        text: Text_System;

        defer free(*text);
        load_test_font(*text);

        // The stem of an "l" is wider than a pixel at this size.
        glyph := glyph_of(*text, "l", 18);
        base := stem_start(*text, glyph, 5);
        ink := ink_of(*text, glyph);

        for phase: 1..SUBPIXEL_PHASES - 1 {
            shifted := glyph_at_phase(*text, glyph, phase);
            moved := stem_start(*text, shifted, 5) - base;
            wanted := cast(float) phase / SUBPIXEL_PHASES;

            expect(abs(moved - wanted) < 0.02, tprint("phase % moves the stem by % of a pixel, moved by %", phase, wanted, moved));
            expect(abs(ink_of(*text, shifted) - ink) < 0.1, "shifting keeps the amount of ink");
        }

        expect_equal(glyph_at_phase(*text, glyph, 0).u0, glyph.u0);
    } @test @needs(.TEST_FONT)

    a_shifted_glyph_is_cached :: () {
        text: Text_System;

        defer free(*text);
        load_test_font(*text);

        glyph := glyph_of(*text, "e", 14);
        first := glyph_at_phase(*text, glyph, 2);
        version := text.atlas.version;
        again := glyph_at_phase(*text, glyph, 2);

        expect_equal(again.u0, first.u0);
        expect_equal(again.v0, first.v0);
        expect_equal(text.atlas.version, version);
    } @test @needs(.TEST_FONT)
}
