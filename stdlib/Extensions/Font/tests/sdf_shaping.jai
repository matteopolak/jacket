// Ours: `shaped_sdf_run` lays text out in ems for SDF glyphs, in bidirectional order, with each span's
// font; with the test font (DejaVu Sans), HarfBuzz joins and places the glyphs.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Font";

a_synthetic_run_has_one_cluster_per_character :: () {
    text: Text_System;

    defer free(*text);
    add_synthetic_font(*text);

    run := shaped_sdf_run(*text, "abc", .[.{ 0, .SANS }]);

    require(run.clusters.count == 3);
    expect_equal(run.clusters[1].start, 1);
    expect_equal(run.clusters[1].end, 2);
    expect_near(run.width, 1.8, 0.0001);
    expect_equal(run.glyphs.count, 0); // a synthetic font draws nothing
} @test

// As in point-sized text, a tab is as wide as four spaces and draws nothing.
a_tab_is_four_spaces_wide :: () {
    text: Text_System;

    defer free(*text);
    add_synthetic_font(*text);

    run := shaped_sdf_run(*text, "a\tb", .[.{ 0, .SANS }]);

    require(run.clusters.count == 3);
    expect_near(run.clusters[1].width, 2.4, 0.0001);
    expect_near(run.clusters[2].x, 3.0, 0.0001);
} @test

the_same_string_and_fonts_give_the_cached_run :: () {
    text: Text_System;

    defer free(*text);
    add_synthetic_font(*text);

    first := shaped_sdf_run(*text, "abc", .[.{ 0, .SANS }]);
    again := shaped_sdf_run(*text, "abc", .[.{ 0, .SANS }]);
    other := shaped_sdf_run(*text, "abc", .[.{ 0, .SANS }], .RIGHT_TO_LEFT);

    expect(first == again);
    expect(first != other);
} @test

hebrew_letters_show_right_to_left_in_any_font :: () {
    text: Text_System;

    defer free(*text);
    add_synthetic_font(*text);

    run := shaped_sdf_run(*text, "ab \xd7\x90\xd7\x91", .[]);
    starts: [..] int;

    defer array_free(starts);
    for run.clusters array_add(*starts, it.start);

    expect_equal(starts, int.[0, 1, 2, 5, 3]);
    expect(run.clusters[3].rtl && run.clusters[3].x < run.clusters[4].x);
    expect(!run.rtl); // the first strong letter is Latin

    expect(shaped_sdf_run(*text, "\xd7\x90 ab", .[]).rtl);
    expect(shaped_sdf_run(*text, "ab", .[], .RIGHT_TO_LEFT).rtl);
} @test

#if OS != .WASM {
    #import "Extensions/System";

    test_font :: (text: *Text_System) -> Font_Id {
        path := environment_variable("JAIC_TEST_FONT_PATH");
        if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

        font, ok := load_font(text, path);

        expect(ok, "the test font loads");

        return font;
    }

    lam_and_alef_join_into_one_sdf_glyph :: () {
        text: Text_System;

        defer free(*text);
        font := test_font(*text);

        run := shaped_sdf_run(*text, "\xd9\x84\xd8\xa7", .[.{ 0, font }]);

        require(run.clusters.count == 1);
        expect_equal(run.clusters[0].end, 4);
        expect(run.clusters[0].rtl);
        require(run.glyphs.count == 1);
        expect(run.glyphs[0].glyph.visible);
        expect_near(run.width, run.clusters[0].width, 0.0001);
    } @test @needs(.TEST_FONT)

    a_span_switches_the_font :: () {
        text: Text_System;

        defer free(*text);
        font := test_font(*text);

        add_synthetic_font(*text); // `.SANS` draws nothing

        run := shaped_sdf_run(*text, "abcd", .[.{ 0, font }, .{ 2, .SANS }]);

        require(run.clusters.count == 4);
        expect_equal(run.glyphs.count, 2);
        expect(run.glyphs[1].cluster == 1);
        expect_near(run.clusters[3].width, 0.6, 0.0001);
    } @test @needs(.TEST_FONT)

    a_glyph_by_character_and_by_shaping_is_one_atlas_entry :: () {
        text: Text_System;

        defer free(*text);
        font := test_font(*text);

        by_character := get_sdf_glyph(*text, #char "A", font);
        run := shaped_sdf_run(*text, "A", .[.{ 0, font }]);

        require(run.glyphs.count == 1);
        expect_equal(run.glyphs[0].glyph.u0, by_character.u0);
        expect_equal(run.glyphs[0].glyph.v0, by_character.v0);
    } @test @needs(.TEST_FONT)

    kerning_moves_a_shaped_pair_closer :: () {
        text: Text_System;

        defer free(*text);
        font := test_font(*text);

        pair := shaped_sdf_run(*text, "AV", .[.{ 0, font }]).width;
        a := shaped_sdf_run(*text, "A", .[.{ 0, font }]).width;
        v := shaped_sdf_run(*text, "V", .[.{ 0, font }]).width;

        expect(pair < a + v);
    } @test @needs(.TEST_FONT)
}
