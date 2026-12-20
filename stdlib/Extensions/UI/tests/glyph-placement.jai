// Text sits on whole device pixels down the page, and across it on a quarter pixel with its own bitmap.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";
    #import "Math";
    #import "Extensions/System";

    // The glyph quads of "Hxl" drawn at each of `xs` in one UI, so they share one atlas.
    shown_glyphs :: (scale: float, xs: [] float, y: float) -> [] Draw_Cmd {
        ui := headless(.{ scale = scale });

        defer free(*ui);

        path := environment_variable("JAIC_TEST_FONT_PATH");
        if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

        font, ok := load_font(*ui.text, path);

        expect(ok, "the test font loads");
        set_default_font(*ui.text, .SANS, font);

        for xs draw_text(*ui, it, y, "Hxl", .{ size = 13 });

        found: [..] Draw_Cmd;
        found.allocator = temp;

        for ui.draw.cmds if it.kind == .GLYPH array_add(*found, it);

        return found;
    }

    on_whole_pixels :: (value: float, scale: float) -> bool {
        device := value * scale;
        return abs(device - floor(device + 0.5)) < 0.001;
    }

    glyph_rows_sit_on_whole_device_pixels :: () {
        for scale: float.[1, 1.5, 2, 3] {
            glyphs := shown_glyphs(scale, .[10.37], 20.61);

            require(glyphs.count == 3);

            for glyphs {
                expect(on_whole_pixels(it.rect.y, scale), tprint("scale %: a glyph's top is a whole device pixel", scale));
                expect(on_whole_pixels(it.rect.x, scale), tprint("scale %: a glyph's left is a whole device pixel", scale));
            }
        }
    } @test @needs(.TEST_FONT)

    a_glyph_between_pixels_uses_the_shifted_bitmap :: () {
        // Whole, quarter, half and a whole pixel on; three glyphs each.
        glyphs := shown_glyphs(1, .[10, 10.25, 10.5, 11], 20);

        require(glyphs.count == 12);

        whole := glyphs[0];
        quarter := glyphs[3];
        half := glyphs[6];
        next := glyphs[9];

        // The same glyph at another quarter reads a different part of the atlas.
        expect(whole.uv.x != quarter.uv.x || whole.uv.y != quarter.uv.y);
        expect(quarter.uv.x != half.uv.x || quarter.uv.y != half.uv.y);

        // A shift of a whole pixel reuses the bitmap and moves the quad.
        expect_equal(next.uv.x, whole.uv.x);
        expect_equal(next.uv.y, whole.uv.y);
        expect(abs(next.rect.x - whole.rect.x - 1) < 0.001);
    } @test @needs(.TEST_FONT)

    a_glyph_near_the_next_pixel_rounds_up_to_it :: () {
        glyphs := shown_glyphs(1, .[11, 10.9], 20);

        require(glyphs.count == 6);

        expect_equal(glyphs[3].uv.x, glyphs[0].uv.x);
        expect_equal(glyphs[3].uv.y, glyphs[0].uv.y);
        expect(abs(glyphs[3].rect.x - glyphs[0].rect.x) < 0.001);
    } @test @needs(.TEST_FONT)
}
