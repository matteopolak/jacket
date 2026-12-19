// Text layout and the `Text` component: wrapping, alignment, overflow, rich text, outlines and shadows,
// and scenes saved with the old `Text_Label` name. Layout needs no GPU. With synthetic fonts every
// character is 0.6 of the size wide, an ascent of 0.8 and a descent of 0.2, and draws nothing.
#import "Basic";
#import "String";
#import "Extensions/Linear";
#import "Extensions/Testing";
Files :: #import "Extensions/File";
Font_Module :: #import "Extensions/Font";
#import "Extensions/System";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

synthetic_fonts :: () -> Game_Fonts {
    fonts: Game_Fonts;
    fonts.synthetic = true;
    return fonts;
}

laid_out :: (fonts: *Game_Fonts, text: Text, wrap := 0.0) -> Text_Layout {
    layout: Text_Layout;
    layout_text(fonts, text, .{ right = wrap, left = wrap }, *layout);
    return layout;
}

// The folder of the real font the tests draw with: `JAIC_TEST_FONT_PATH`'s, else DejaVu Sans's. "" when
// there is none, and the tests that need it check nothing.
test_font_folder :: () -> string, string {
    path := environment_variable("JAIC_TEST_FONT_PATH");
    if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";
    if !Files.is_file(path) return "", "";

    info, ok := font_info_of(path);
    if !ok return "", "";

    return Files.parent(path), info;
}

font_info_of :: (path: string) -> string, bool {
    info, ok := Font_Module.font_info(path);
    if !ok return "", false;

    family := intern(info.family);

    Font_Module.free(*info);

    return family, true;
}

real_fonts :: (folder: string) -> Game_Fonts {
    fonts: Game_Fonts;
    fonts.root = folder;
    return fonts;
}

right_to_left_text_without_a_box_wraps_into_the_room_on_its_left :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    hebrew := Text.{ text = "\xd7\x90\xd7\x91 \xd7\x92\xd7\x93", size = 10 }; // two words, 12 wide each
    latin := Text.{ text = "ab cd", size = 10 };
    room_left := Text_Wrap.{ right = 1000, left = 20 };
    room_right := Text_Wrap.{ right = 20, left = 1000 };

    layout: Text_Layout;

    defer array_free(layout.quads);

    layout_text(*fonts, hebrew, room_left, *layout);
    expect_equal(layout.lines, 2);
    layout_text(*fonts, hebrew, room_right, *layout);
    expect_equal(layout.lines, 1);

    layout_text(*fonts, latin, room_left, *layout);
    expect_equal(layout.lines, 1);
    layout_text(*fonts, latin, room_right, *layout);
    expect_equal(layout.lines, 2);

    // Centered text grows both ways and does not wrap.
    layout_text(*fonts, .{ text = "ab cd", size = 10, align = .CENTER }, room_right, *layout);
    expect_equal(layout.lines, 1);
} @test

lines_wrap_between_words_at_the_box_width :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    layout := laid_out(*fonts, .{ text = "hello world", size = 10, box = .{ 40, 0 } });

    defer array_free(layout.quads);

    expect_equal(layout.lines, 2); // "hello" is 30 wide; "hello world" is 66
    expect_equal(layout.width, 40.0);
    expect_equal(layout.height, 2 * 12.5);
    expect(!layout.overflowed);

    unbounded := laid_out(*fonts, .{ text = "hello world", size = 10 });

    defer array_free(unbounded.quads);

    expect_equal(unbounded.lines, 1);
    expect_equal(unbounded.width, 66.0);

    // With no box, the caller's width wraps it.
    wrapped := laid_out(*fonts, .{ text = "hello world", size = 10 }, wrap = 40);

    defer array_free(wrapped.quads);

    expect_equal(wrapped.lines, 2);
    expect_equal(wrapped.width, 30.0);
} @test

newlines_break_lines_and_a_long_word_breaks_between_letters :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    lines := laid_out(*fonts, .{ text = "a\nb\n\nc", size = 10 });

    defer array_free(lines.quads);

    expect_equal(lines.lines, 4);

    long := laid_out(*fonts, .{ text = "abcdefghij", size = 10, box = .{ 40, 0 } });

    defer array_free(long.quads);

    expect_equal(long.lines, 2); // six letters (36) fit a line of 40
} @test

letter_spacing_and_line_height_scale_with_the_size :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    layout := laid_out(*fonts, .{ text = "ab\ncd", size = 20, letter_spacing = 0.1, line_height = 2 });

    defer array_free(layout.quads);

    // Two letters of 12 with 2 between them; no spacing after the last.
    expect(abs(layout.width - 26) < 0.001);
    expect(abs(layout.height - 80) < 0.001);
} @test

text_that_does_not_fit_is_cut_ended_or_shrunk :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    one_line := Vec2.{ 40, 12.5 };

    visible := laid_out(*fonts, .{ text = "hello world", size = 10, box = one_line });

    defer array_free(visible.quads);

    expect_equal(visible.lines, 2);

    clipped := laid_out(*fonts, .{ text = "hello world", size = 10, box = one_line, overflow = .CLIP });

    defer array_free(clipped.quads);

    expect_equal(clipped.lines, 1);
    expect(clipped.overflowed);

    ended := laid_out(*fonts, .{ text = "hello world", size = 10, box = one_line, overflow = .ELLIPSIS });

    defer array_free(ended.quads);

    expect_equal(ended.lines, 1);
    expect(ended.overflowed);

    shrunk := laid_out(*fonts, .{ text = "hello world", size = 10, box = one_line, overflow = .SHRINK });

    defer array_free(shrunk.quads);

    expect_equal(shrunk.lines, 1);
    expect(shrunk.size < 10 && shrunk.size * 6.6 <= 40.001);
    expect(shrunk.overflowed);

    fits := laid_out(*fonts, .{ text = "hi", size = 10, box = one_line, overflow = .SHRINK });

    defer array_free(fits.quads);

    expect_equal(fits.size, 10.0);
    expect(!fits.overflowed);
} @test

rich_markup_is_not_measured_and_unknown_tags_stay :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    marked := laid_out(*fonts, .{ text = "[b]ab[/b] [color=#ff0000]c[/color]", size = 10, rich = true });

    defer array_free(marked.quads);

    expect_equal(marked.width, 24.0); // "ab c"

    plain := laid_out(*fonts, .{ text = "[b]ab[/b]", size = 10 });

    defer array_free(plain.quads);

    expect_equal(plain.width, 54.0); // markup is text when `rich` is off

    kept := laid_out(*fonts, .{ text = "[[b] [x]", size = 10, rich = true });

    defer array_free(kept.quads);

    expect_equal(kept.width, 42.0); // "[b] [x]"
} @test

the_anchor_is_on_the_side_align_and_vertical_name :: () {
    fonts := synthetic_fonts();

    defer free(*fonts);

    // Synthetic glyphs draw nothing, so the block's place is read from a real font below; here its size.
    centered := laid_out(*fonts, .{ text = "abcd", size = 10, align = .CENTER, vertical = .MIDDLE, box = .{ 100, 50 } });

    defer array_free(centered.quads);

    expect_equal(centered.width, 100.0);
    expect_equal(centered.height, 50.0);
} @test

a_real_font_places_glyphs_by_alignment_and_draws_effects_under_them :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    left := laid_out(*fonts, .{ text = "Hello", font = intern(family), size = 32 });

    defer array_free(left.quads);

    expect_equal(left.quads.count, 5);

    // A glyph's quad reaches past its outline by the field's spread.
    pad := cast(float) Font_Module.SDF_SPREAD_PIXELS / Font_Module.SDF_PIXELS * 32 + 0.01;

    expect(left.quads[0].x >= -pad && left.quads[0].y >= -pad); // below and right of the anchor

    for left.quads expect(it.uv.z > it.uv.x && it.uv.w > it.uv.y);

    right := laid_out(*fonts, .{ text = "Hello", font = intern(family), size = 32, align = .RIGHT, vertical = .BOTTOM });

    defer array_free(right.quads);

    expect(right.quads[4].x + right.quads[4].w <= pad);
    expect(right.quads[0].y < 0);
    expect(abs(right.quads[0].x - left.quads[0].x + left.width) < 0.001);

    styled := laid_out(*fonts, .{ text = "Hello", font = intern(family), size = 32, outline_width = 0.05, shadow_offset = .{ 0.05, 0.05 } });

    defer array_free(styled.quads);

    expect_equal(styled.quads.count, 15); // shadows, then outlines, then letters

    shadow := styled.quads[0];
    ring := styled.quads[5];
    letter := styled.quads[10];

    expect(ring.edge < letter.edge && shadow.edge == ring.edge);
    expect(abs(shadow.x - (letter.x + 0.05 * 32)) < 0.001);
    expect_equal(ring.x, letter.x);
} @test @needs(.TEST_FONT)

rich_text_with_a_real_font_picks_the_bold_face_and_colors :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    bold := font_for(*fonts, family, 700, false);
    regular := font_for(*fonts, family, 400, false);

    // The test font's folder may hold only the regular face; then bold falls back to it.
    layout := laid_out(*fonts, .{ text = "a[b]a[/b][color=#ff0000]a[/color]", font = intern(family), size = 32, rich = true });

    defer array_free(layout.quads);

    expect_equal(layout.quads.count, 3);

    if bold != regular expect(layout.quads[0].uv.x != layout.quads[1].uv.x);

    expect(layout.quads[2].color.r > 0.99 && layout.quads[2].color.g < 0.01);
    expect(layout.quads[0].color.g > 0.99);
} @test @needs(.TEST_FONT)

clipping_cuts_quads_and_their_texture_coordinates_together :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    whole := laid_out(*fonts, .{ text = "W", font = intern(family), size = 40 });

    defer array_free(whole.quads);

    cut := laid_out(*fonts, .{ text = "W", font = intern(family), size = 40, box = .{ 20, 100 }, overflow = .CLIP });

    defer array_free(cut.quads);

    expect_equal(cut.quads.count, 1);

    a := whole.quads[0];
    b := cut.quads[0];

    expect(b.x + b.w <= 20.001);
    // The cut keeps the same texels per unit.
    expect(abs((b.uv.z - b.uv.x) / b.w - (a.uv.z - a.uv.x) / a.w) < 1.0e-5);
} @test @needs(.TEST_FONT)

hebrew_letters_are_drawn_right_to_left :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    alef := laid_out(*fonts, .{ text = "\xd7\x90", font = intern(family), size = 32 });

    defer array_free(alef.quads);

    word := laid_out(*fonts, .{ text = "\xd7\x90\xd7\x91", font = intern(family), size = 32 }); // alef bet

    defer array_free(word.quads);

    require(alef.quads.count == 1 && word.quads.count == 2);

    // Alef, the first letter, is the quad on the right.
    right := ifx word.quads[0].x > word.quads[1].x then word.quads[0] else word.quads[1];

    expect_equal(right.uv.x, alef.quads[0].uv.x);
} @test @needs(.TEST_FONT)

lam_and_alef_draw_as_one_joined_glyph :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    layout := laid_out(*fonts, .{ text = "\xd9\x84\xd8\xa7", font = intern(family), size = 32 });

    defer array_free(layout.quads);

    expect_equal(layout.quads.count, 1);
} @test @needs(.TEST_FONT)

a_kerned_pair_is_narrower_than_its_letters_apart :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    a := laid_out(*fonts, .{ text = "A", font = intern(family), size = 32 });
    v := laid_out(*fonts, .{ text = "V", font = intern(family), size = 32 });
    pair := laid_out(*fonts, .{ text = "AV", font = intern(family), size = 32 });

    defer array_free(a.quads);
    defer array_free(v.quads);
    defer array_free(pair.quads);

    expect(pair.width < a.width + v.width - 0.5);
    // The V is drawn where the measured width put it.
    expect(abs(pair.quads[1].x - v.quads[0].x - (pair.width - v.width)) < 0.01);
} @test @needs(.TEST_FONT)

// The leftmost and rightmost ink of a layout's letters.
ink_span :: (layout: Text_Layout) -> left: float, right: float {
    left := FLOAT_MAX;
    right := -FLOAT_MAX;

    for layout.quads {
        left = min(left, it.x);
        right = max(right, it.x + it.w);
    }

    return left, right;
}

each_paragraph_starts_on_its_own_side :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    font := intern(family);
    latin := laid_out(*fonts, .{ text = "ab", font = font, size = 20, box = .{ 200, 0 } });
    hebrew := laid_out(*fonts, .{ text = "\xd7\x90\xd7\x91", font = font, size = 20, box = .{ 200, 0 } });
    both := laid_out(*fonts, .{ text = "ab\n\xd7\x90\xd7\x91", font = font, size = 20, box = .{ 200, 0 } });

    defer array_free(latin.quads);
    defer array_free(hebrew.quads);
    defer array_free(both.quads);

    latin_left, latin_right := ink_span(latin);
    hebrew_left, hebrew_right := ink_span(hebrew);

    // `START`, the default, is the left for Latin and the right for Hebrew: a Hebrew block hangs left of
    // its anchor, a Latin one right of it. Quads reach past the letters by the distance field's padding.
    pad := 20.0 * 8 / 48;

    expect(latin_left > -pad && latin_right < 100);
    expect(hebrew_left > -100 && hebrew_right < pad);

    // A block anchors as its first line does; each line starts on its own side.
    require(both.quads.count == 4);
    expect(both.quads[0].x < 100 && both.quads[1].x < 100);
    expect(both.quads[2].x > 100 && both.quads[3].x > 100);

    // `LEFT` still means the left.
    left := laid_out(*fonts, .{ text = "\xd7\x90\xd7\x91", font = font, size = 20, box = .{ 200, 0 }, align = .LEFT });

    defer array_free(left.quads);

    left_edge, left_right := ink_span(left);

    expect(left_edge > -pad && left_right < 100);
} @test @needs(.TEST_FONT)

right_to_left_text_without_a_box_hangs_left_of_its_anchor :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    layout := laid_out(*fonts, .{ text = "\xd7\x90\xd7\x91", font = intern(family), size = 20 });

    defer array_free(layout.quads);

    left, right := ink_span(layout);

    // Quads reach past the letters by the distance field's padding.
    expect(left < -10 && right < 20.0 * 8 / 48);
} @test @needs(.TEST_FONT)

a_wrapped_hebrew_paragraph_reads_from_the_top_right :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    font := intern(family);
    alef := laid_out(*fonts, .{ text = "\xd7\x90", font = font, size = 20 });

    defer array_free(alef.quads);

    // alef bet, then gimel dalet: too wide for one line.
    layout := laid_out(*fonts, .{ text = "\xd7\x90\xd7\x91 \xd7\x92\xd7\x93", font = font, size = 20, box = .{ 30, 0 } });

    defer array_free(layout.quads);

    require(layout.lines == 2 && layout.quads.count == 4);

    // The first word is on the top line, with alef, its first letter, on the right.
    top := layout.quads[0].y;

    for layout.quads if it.uv.x == alef.quads[0].uv.x {
        expect_equal(it.y, top);
        expect(it.x > layout.quads[0].x || it.x > layout.quads[1].x);
    }
} @test @needs(.TEST_FONT)

a_cut_right_to_left_line_ends_with_the_ellipsis_on_its_left :: () {
    folder, family := test_font_folder();
    if !expect(folder.count > 0, "no test font") return;

    fonts := real_fonts(folder);

    defer free(*fonts);

    font := intern(family);
    dots := laid_out(*fonts, .{ text = "\xe2\x80\xa6", font = font, size = 20 });

    defer array_free(dots.quads);

    words := "\xd7\x90\xd7\x91 \xd7\x92\xd7\x93 \xd7\x94\xd7\x95 \xd7\x96\xd7\x97";
    layout := laid_out(*fonts, .{ text = words, font = font, size = 20, box = .{ 60, 25 }, overflow = .ELLIPSIS });

    defer array_free(layout.quads);

    require(dots.quads.count == 1 && layout.overflowed);

    leftmost := layout.quads[0];
    for layout.quads if it.x < leftmost.x leftmost = it;

    expect_equal(leftmost.uv.x, dots.quads[0].uv.x);
} @test @needs(.TEST_FONT)

a_scene_with_text_labels_loads_them_as_text :: () {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);

    SCENE :: #string JSON
{
  "format": "jacket-scene",
  "version": 1,
  "entities": [
    { "id": 0, "components": { "Text_Label": { "text": "Score: 0", "size": 24, "color": "#ff0000ff", "screen_space": false } } }
  ]
}
JSON;

    result := load_scene(game, SCENE);

    expect(result.ok);
    expect_equal(result.warnings, 0);

    text := get(*game.world, result.entities[0], Text);

    expect(text != null);
    expect_equal(text.text, "Score: 0");
    expect_equal(text.size, 24.0);
    expect(!text.screen_space);
    expect(text.color.r > 0.99 && text.color.g < 0.01);

    // Saved again, it is a `Text`.
    builder: String_Builder;

    save_scene(*game.world, *game.assets, *builder);
    saved := builder_to_string(*builder,, temp);

    expect(contains(saved, "\"Text\""));
    expect(!contains(saved, "Text_Label"));
} @test
