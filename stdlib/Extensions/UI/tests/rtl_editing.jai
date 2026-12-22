// Ours: arrow keys move the caret as a mixed-direction line shows it, a plain arrow collapses a
// selection to the side shown that way, up and down keep the caret's place on screen, and highlighted
// lines are drawn shaped whole. Uses the test font (DejaVu Sans) for its Hebrew glyphs.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/UI";
    #import "Extensions/Font";
    #import "Extensions/System";
    #import "Extensions/Testing";

    LINE :: "ab \xd7\x90\xd7\x91"; // "ab ", then alef bet shown right to left

    with_test_font :: (ui: *UI_State) {
        path := environment_variable("JAIC_TEST_FONT_PATH");
        if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

        font, ok := load_font(*ui.text, path);

        expect(ok, "the test font loads");
        set_default_font(*ui.text, .SANS, font);
        set_default_font(*ui.text, .MONO, font);
    }

    right_arrow_walks_hebrew_from_its_left_edge :: () {
        ui := headless();

        defer free(*ui);
        with_test_font(*ui);

        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, LINE);
        move_caret(*edit, 2);

        style := Text_Style.{ size = 16 };
        seen: [..] int;

        defer array_free(seen);

        for 1..4 {
            move_visually(*ui, *edit, 1, style);
            array_add(*seen, edit.cursor);
        }

        // At the right edge, the start of the Hebrew word, the caret stays.
        expect_equal(seen, int.[7, 5, 3, 3]);
    } @test @needs(.TEST_FONT)

    left_arrow_collapses_a_selection_to_its_left_side :: () {
        ui := headless();

        defer free(*ui);
        with_test_font(*ui);

        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, LINE);

        // Alef alone, selected: its start is its right side.
        move_caret(*edit, 3);
        move_caret(*edit, 5, extend = true);
        move_visually(*ui, *edit, -1, .{ size = 16 });

        expect_equal(edit.cursor, 5);
        expect(!has_selection(*edit));
    } @test @needs(.TEST_FONT)

    the_left_edge_of_a_right_to_left_line_leads_to_the_next_line :: () {
        ui := headless();

        defer free(*ui);
        with_test_font(*ui);

        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "\xd7\x90\xd7\x91\nx");
        move_caret(*edit, 4); // the end of the Hebrew line, shown on its left

        move_visually(*ui, *edit, -1, .{ size = 16 });

        expect_equal(edit.cursor, 5);
    } @test @needs(.TEST_FONT)

    up_and_down_keep_the_caret_near_its_place_on_screen :: () {
        ui := headless();

        defer free(*ui);
        with_test_font(*ui);

        edit: Text_Edit;

        defer free(*edit);

        // In "a אב b" no caret sits at bet's left edge: offset 2 is at alef's right edge.
        mixed := "a \xd7\x90\xd7\x91 b";
        style := Text_Style.{ size = 16 };
        run := shaped_run(*ui.text, mixed, style);

        require(run.clusters.count == 6 && run.clusters[2].start == 4);
        bet := run.clusters[2];

        set_contents(*edit, tprint("x\n%", mixed));
        edit.goal_x = bet.x + 1;
        move_vertically(*ui, *edit, 1, style);

        line, column := caret_position(*edit);

        expect_equal(line, 1);
        expect(abs(text_offset_x(*ui.text, mixed, column, style) - edit.goal_x) < bet.width);
    } @test @needs(.TEST_FONT)

    highlight_spans_color_the_shaped_line_in_place :: () {
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);
        with_test_font(*ui);

        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, LINE);

        RED :: #run rgb(231, 17, 44);

        build :: (edit: *Text_Edit) {
            // Alef red, in the middle of the text but at the right end of the line.
            mark_alef :: (line: string, line_start: int, data: *void, spans: *[..] Highlight_Span) {
                array_add(spans, .{ start = 3, end = 5, color = RED });
            }

            for column(.{ grow = 1 }) text_editor(edit, .{ highlight = mark_alef, size = 16 });
        }

        mount(*ui, *edit, build);
        frame(*ui);

        left := FLOAT_MAX;
        right := -FLOAT_MAX;
        red := 0;

        for ui.draw.cmds {
            if it.kind != .GLYPH continue;

            left = min(left, it.rect.x);
            right = max(right, it.rect.x + it.rect.w);
            if it.color == RED red += 1;
        }

        // Drawn as one shaped line, the ink stays within the line's width; alef is the only red glyph.
        expect_equal(red, 1);
        expect(right - left <= text_width(*ui.text, LINE, .{ font = .MONO, size = 16 }) + 1);
    } @test @needs(.TEST_FONT)
}
