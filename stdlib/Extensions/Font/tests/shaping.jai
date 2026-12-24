// test: skip_on(.WASM, mode = .INTERP, reason = "the wasm interpreter runs no C library, and FreeType is one")
// Ours: shaping with the test font (DejaVu Sans, which has Hebrew and Arabic glyphs): right-to-left
// order, joined letters, marks and carets.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/System";
    #import "Extensions/Testing";
    #import "Extensions/Font";

    shaping_font :: (text: *Text_System) -> Text_Style {
        path := environment_variable("JAIC_TEST_FONT_PATH");
        if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

        font, ok := load_font(text, path);

        expect(ok, "the test font loads");

        return .{ font = font, size = 20 };
    }

    hebrew_shows_right_to_left :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        run := shaped_run(*text, "\xd7\x90\xd7\x91", style); // alef bet

        require(run.clusters.count == 2);

        // Bet, the second letter, is on the left.
        expect_equal(run.clusters[0].start, 2);
        expect_equal(run.clusters[1].start, 0);
        expect(run.clusters[0].rtl && run.clusters[1].rtl);
        expect(run.clusters[0].x < run.clusters[1].x);
    } @test @needs(.TEST_FONT)

    // The pair adjustment is what the shaper does to the pair, so measuring a string, drawing it and the
    // adjustment agree whichever table (GPOS or `kern`) the font keeps its kerning in.
    pair_kerning_is_the_shapers_adjustment :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);
        style.size = 48;

        adjustment := pair_kerning(*text, #char "A", #char "V", style);
        width := text_width(*text, "AV", style);

        expect(adjustment < 0, tprint("%", adjustment));
        expect_near(width, glyph_advance(*text, #char "A", style) + glyph_advance(*text, #char "V", style) + adjustment, 0.001);
        expect_equal(pair_kerning(*text, #char "A", #char "V", style), adjustment);
    } @test @needs(.TEST_FONT)

    a_left_to_right_line_shows_hebrew_words_in_place :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        run := shaped_run(*text, "ab \xd7\x90\xd7\x91", style);
        starts: [..] int;

        defer array_free(starts);
        for run.clusters array_add(*starts, it.start);

        expect_equal(starts, int.[0, 1, 2, 5, 3]);
        expect(!run.clusters[0].rtl && run.clusters[4].rtl);
    } @test @needs(.TEST_FONT)

    a_font_without_a_letter_borrows_it_from_the_default_font :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        set_default_font(*text, .SANS, style.font);

        // This font has only a few characters: "A" but no "b".
        few, ok := load_font(*text, #run tprint("%/../../../Simp/tests/fixtures/feature-font.ttf", #filepath));

        require(ok);

        run := shaped_run(*text, "Ab", .{ font = few, size = 20 });
        alone := shaped_run(*text, "b", style);

        require(run.glyphs.count == 2 && alone.glyphs.count == 1);
        expect(run.glyphs[1].glyph.visible);
        expect_near(run.glyphs[1].glyph.advance, alone.glyphs[0].glyph.advance, 0.001);
        expect_near(run.glyphs[1].glyph.width, alone.glyphs[0].glyph.width, 0.001);
    } @test @needs(.TEST_FONT)

    lam_and_alef_join_into_one_glyph :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        run := shaped_run(*text, "\xd9\x84\xd8\xa7", style); // lam alef

        require(run.clusters.count == 1);
        expect_equal(run.clusters[0].start, 0);
        expect_equal(run.clusters[0].end, 4);
        expect_equal(run.glyphs.count, 1);
    } @test @needs(.TEST_FONT)

    a_combining_mark_shares_its_letter_cluster :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        // No character is an x with an acute, so the mark stays a glyph of its own.
        run := shaped_run(*text, "x\xcc\x81m", style);

        require(run.clusters.count == 2);
        expect_equal(run.clusters[0].end, 3);
        require(run.glyphs.count == 3);

        // The accent sits over the x, not after it.
        expect(run.glyphs[1].x < run.clusters[1].x);
    } @test @needs(.TEST_FONT)

    carets_in_right_to_left_text_start_on_the_right :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        hebrew := "\xd7\x90\xd7\x91";
        width := text_width(*text, hebrew, style);

        expect_equal(text_offset_x(*text, hebrew, 0, style), width);
        expect_equal(text_offset_x(*text, hebrew, hebrew.count, style), 0.0);
        expect(text_offset_x(*text, hebrew, 2, style) < width);

        expect_equal(index_at_x(*text, hebrew, style, width + 5), 0);
        expect_equal(index_at_x(*text, hebrew, style, -5), hebrew.count);
    } @test @needs(.TEST_FONT)

    the_caret_steps_through_mixed_text_in_screen_order :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        line := "ab \xd7\x90\xd7\x91"; // "ab ", then alef bet shown right to left
        stops: [..] int;

        defer array_free(stops);

        offset := 0;

        while true {
            next, moved := caret_step(*text, line, offset, style, 1);
            if !moved break;

            array_add(*stops, next);
            offset = next;
        }

        // Past the space the caret jumps to the Hebrew word's left edge, its end, then walks back.
        expect_equal(stops, int.[1, 2, 7, 5, 3]);

        back, moved := caret_step(*text, line, 3, style, -1);

        expect(moved);
        expect_equal(back, 5);
    } @test @needs(.TEST_FONT)

    a_range_across_a_change_of_direction_shows_in_two_stretches :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        line := "ab \xd7\x90\xd7\x91";
        extents: [..] Text_Extent;

        defer array_free(extents);

        // b, the space and alef: alef is at the right end, with bet between it and the space.
        range_extents(*text, line, 1, 5, style, *extents);

        require(extents.count == 2);
        expect(extents[0].x < extents[1].x);
        expect_near(extents[1].x + extents[1].width, text_width(*text, line, style), 0.01);
    } @test @needs(.TEST_FONT)

    a_measured_character_is_its_shaped_width :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        expect_equal(glyph_advance(*text, #char "m", style), text_width(*text, "m", style));
        expect(text_width(*text, "mm", style) > text_width(*text, "m", style));
    } @test @needs(.TEST_FONT)

    // Ours: laying out a long line takes time in proportion to its length, not to its square.
    a_long_line_is_laid_out_in_linear_time :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        for unit: string.["ab ", "\xd7\x90\xd7\x91 "] {
            builder: String_Builder;

            for 1..100000 / unit.count append(*builder, unit);

            line := builder_to_string(*builder);

            defer free(line);
            started := current_time_monotonic();
            run := shaped_run(*text, line, style);
            sdf := shaped_sdf_run(*text, line, .[.{ 0, style.font }]);

            expect(to_float64_seconds(current_time_monotonic() - started) < 20);
            require(run.clusters.count == sdf.clusters.count);

            // Every cluster ends where the next one in the text starts.
            total := 0;

            for run.clusters total += it.end - it.start;

            expect_equal(total, line.count);

            total = 0;

            for sdf.clusters total += it.end - it.start;

            expect_equal(total, line.count);
            reset_temporary_storage();
        }
    } @test @needs(.TEST_FONT)

    // Ours: a size no font can be set to draws at the largest one instead of overflowing.
    a_size_past_the_largest_draws_at_the_largest :: () {
        text: Text_System;

        defer free(*text);
        style := shaping_font(*text);

        style.size = 65535;
        widest := text_width(*text, "Ag", style);
        tallest := font_metrics(*text, style.font, style.size).line_height;
        zero := 0.0;

        for size: float.[1.0e9, 1.0e20, cast(float) (1 / zero)] {
            style.size = size;
            expect_equal(text_width(*text, "Ag", style), widest);
            expect_equal(font_metrics(*text, style.font, size).line_height, tallest);
        }

        // A size that is no number draws at the smallest.
        style.size = cast(float) (zero / zero);
        expect(text_width(*text, "Ag", style) < 4);
    } @test @needs(.TEST_FONT)
}

#import "Basic";
#import "File";
#import "Extensions/System";
#import "Extensions/Testing";
#import "Extensions/Font";

// The test font's bytes, read while compiling, so the test below runs where the program cannot read
// the font's folder (WebAssembly): `JAIC_TEST_FONT_PATH`'s, else DejaVu Sans where Linux keeps it.
// Empty when the font is missing.
TEST_FONT_BYTES :: #run,host read_test_font();

read_test_font :: () -> string {
    path := environment_variable("JAIC_TEST_FONT_PATH");
    if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

    data, ok := read_entire_file(path, log_errors = false);
    return ifx ok then data else "";
}

// HarfBuzz shapes on every target, WebAssembly included.
a_font_in_memory_shapes_hebrew_right_to_left :: () {
    if !expect(TEST_FONT_BYTES.count > 0, "no test font") return;

    text: Text_System;

    defer free(*text);

    font, ok := load_font_data(*text, copy_string(TEST_FONT_BYTES), "DejaVu Sans");

    require(ok);

    run := shaped_run(*text, "\xd7\x90\xd7\x91", .{ font = font, size = 20 });

    require(run.clusters.count == 2);
    expect_equal(run.clusters[0].start, 2);
    expect(run.clusters[0].rtl);
    expect_equal(run.glyphs.count, 2);
} @test
