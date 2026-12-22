// Theme files and palettes, and repainting when the theme changes in a single window.
#if OS != .WASM {
    #import "Basic";
    Str :: #import "String";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    scaled_theme_multiplies_lengths_and_keeps_colours :: () {
        base := default_theme();
        bigger := scaled_theme(base, 1.5);

        expect_equal(bigger.font_size, base.font_size * 1.5);
        expect_equal(bigger.mono_size, base.mono_size * 1.5);
        expect_equal(bigger.padding, base.padding * 1.5);
        expect_equal(bigger.control_size, base.control_size * 1.5);
        expect_equal(bigger.border_width, base.border_width);
        expect(bigger.accent == base.accent);
    } @test

    theme_survives_a_json_round_trip :: () {
        for mode: Theme_Mode.[.DARK, .LIGHT, .MIDNIGHT, .HIGH_CONTRAST] {
            original := default_theme(mode);

            text := theme_to_json(original);

            defer free(text);

            loaded, error := theme_from_json(text);

            expect_equal(error, "");
            expect_equal(loaded.background, original.background);
            expect_equal(loaded.accent, original.accent);
            expect_near(loaded.selection.a, original.selection.a, 0.003); // colours keep 8 bits
            expect_equal(loaded.padding, original.padding);
            expect_equal(loaded.border_width, original.border_width);
            expect_equal(loaded.font_size, original.font_size);
            expect_equal(loaded.divider_size, original.divider_size);
        }
    } @test

    theme_json_keeps_defaults_for_missing_fields :: () {
        loaded, error := theme_from_json("{\"accent\": \"#102030\", \"padding\": 9.5}");

        expect_equal(error, "");
        expect_equal(loaded.accent, rgb(16, 32, 48));
        expect_equal(loaded.padding, 9.5);
        expect_equal(loaded.text, default_theme().text);

        compact := theme_to_json(default_theme(), false);

        defer free(compact);
        expect(!Str.contains(compact, "\n"));
    } @test

    theme_json_rejects_bad_input :: () {
        base := default_theme(.LIGHT);

        _, error := theme_from_json("{\"acent\": \"#102030\"}", base);

        expect(error != "");

        loaded: Theme;
        loaded, error = theme_from_json("{\"accent\": \"red\"}", base);
        expect(error != "");
        expect_equal(loaded.background, base.background);

        _, error = theme_from_json("{\"accent\": 5}");
        expect(error != "");

        _, error = theme_from_json("{\"padding\": \"wide\"}");
        expect(error != "");

        _, error = theme_from_json("[1]");
        expect(error != "");

        _, error = theme_from_json("{");
        expect(error != "");
    } @test

    colors_convert_to_and_from_hex :: () {
        expect_equal(color_hex(rgb(255, 128, 0)), "#FF8000");
        expect_equal(color_hex(rgb(0, 0, 255, 128)), "#0000FF80");

        color, ok := parse_color("#0a0B0c");

        expect(ok);
        expect_equal(color, rgb(10, 11, 12));

        _, ok = parse_color("#12345");
        expect(!ok);
        _, ok = parse_color("#GG0000");
        expect(!ok);
    } @test

    palettes_differ_and_stay_readable :: () {
        a := default_theme(.DARK);
        b := default_theme(.MIDNIGHT);
        c := default_theme(.HIGH_CONTRAST);

        expect(a.background != b.background);
        expect(b.accent != c.accent);
        expect(c.border_width > a.border_width);
        expect(c.text != c.background);
    } @test

    changing_the_theme_repaints_the_window :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, null, (data: *void) {
            for column(.{ padding = 10 }) {
                button("Go", .{});
            }
        });
        frame(*ui);

        dark := default_theme(.DARK);
        midnight := default_theme(.MIDNIGHT);

        expect(paints(*ui, dark.surface_raised));
        expect(!paints(*ui, midnight.surface_raised));

        set_theme(*ui, midnight);
        frame(*ui);

        expect(paints(*ui, midnight.surface_raised));
        expect(!paints(*ui, dark.surface_raised));
    } @test

    paints :: (ui: *UI_State, color: Color) -> bool {
        for ui.draw.cmds if (it.kind == .RECT || it.kind == .GRADIENT) && it.color == color return true;
        return false;
    }

    theme_json_refuses_sizes_nothing_can_be_drawn_at :: () {
        base := default_theme(.LIGHT);

        for string.["1e40", "-5", "-0.5", "4097", "1e12"] {
            loaded, error := theme_from_json(tprint("{\"font_size\": %}", it), base);

            expect(Str.contains(error, "font_size"), it);
            expect_equal(loaded.font_size, base.font_size);
        }

        for string.["0", "4096"] {
            _, error := theme_from_json(tprint("{\"padding\": %}", it), base);

            expect_equal(error, "");
        }
    } @test
}
