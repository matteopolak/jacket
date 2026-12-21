// Ours: the bundled themes: each sets every role, stays readable, and repaints a window when chosen.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Color";

    // The ratio an app can rely on: text 4.5, and the secondary text, code and status colours of published palettes
    // (Solarized and Catppuccin Latte are designed below the usual 3) at least 2.5. Comments stay at the bottom on purpose.
    TEXT_CONTRAST :: 4.5;
    MUTED_CONTRAST :: 3.0;
    CODE_CONTRAST :: 2.5;

    colour_fields :: () -> [] *Type_Info_Struct_Member {
        found: [..] *Type_Info_Struct_Member;
        found.allocator = temp;
        info := cast(*Type_Info_Struct) type_info(Theme);

        for *info.members if it.type == type_info(Color) array_add(*found, it);

        return found;
    }

    colour_at :: (theme: *Theme, member: *Type_Info_Struct_Member) -> Color {
        return <<cast(*Color) (cast(*u8) theme + member.offset_in_bytes);
    }

    ratio :: (a: Color, b: Color, background: Color) -> float {
        floor := over(background, Color.{ 0, 0, 0, 1 });

        return contrast_ratio(without_alpha(over(a, floor)), without_alpha(floor));
    }

    the_list_starts_with_the_default_and_has_unique_ids :: () {
        themes := bundled_themes();

        expect_equal(themes[0].id, DEFAULT_THEME_ID);
        expect(themes.count >= 6);

        for a: 0..themes.count - 1 {
            expect(themes[a].name.count > 0);

            for b: a + 1..themes.count - 1 expect(themes[a].id != themes[b].id, themes[a].id);
        }

        _, found := bundled_theme("not-a-theme");

        expect(!found);
    } @test

    every_bundled_theme_sets_every_colour :: () {
        sentinel := editor_theme();
        fields := colour_fields();

        for fields {
            <<cast(*Color) (cast(*u8) *sentinel + it.offset_in_bytes) = .{ 0.123, 0.456, 0.789, 0.5 };
        }

        for bundled_themes() {
            theme, found := bundled_theme(it.id, sentinel);
            id := it.id;

            expect(found, id);

            for fields {
                expect(colour_at(*theme, it) != Color.{ 0.123, 0.456, 0.789, 0.5 }, tprint("% leaves % unset", id, it.name));
            }

            // The lengths are the base's.
            expect_equal(theme.font_size, sentinel.font_size);
            expect_equal(theme.panel_radius, sentinel.panel_radius);
        }
    } @test

    every_bundled_theme_has_an_emphasis_ladder :: () {
        for bundled_themes() {
            t, _ := bundled_theme(it.id);
            id := it.id;
            bg := t.editor_surface;

            // Strong text is at least as readable as body text, which is more readable than secondary, then muted.
            expect(ratio(t.text_strong, bg, bg) >= ratio(t.text, bg, bg), tprint("% strong text", id));
            expect(ratio(t.text, bg, bg) > ratio(t.text_secondary, bg, bg), tprint("% secondary text", id));
            expect(ratio(t.text_secondary, bg, bg) >= ratio(t.text_muted, bg, bg), tprint("% muted text", id));
            expect(ratio(t.text_secondary, bg, bg) >= MUTED_CONTRAST, tprint("% secondary text contrast", id));

            // The accent wash is the accent colour made faint.
            expect(t.accent_soft.a > 0 && t.accent_soft.a < 0.5, id);
            expect_equal(t.accent_soft.r, t.accent.r);
            expect(t.caption_size < t.font_size && t.font_size < t.title_size, id);
        }
    } @test

    bundled_themes_say_whether_they_are_dark :: () {
        for bundled_themes() {
            theme, found := bundled_theme(it.id);

            expect(found, it.id);

            expect((luminance(theme.editor_surface) < 0.2) == it.dark, it.id);
        }
    } @test

    bundled_themes_are_readable :: () {
        for bundled_themes() {
            t, found := bundled_theme(it.id);
            id := it.id;

            expect(found, id);

            for surface: Color.[t.editor_surface, t.sidebar, t.panel, t.surface, t.surface_raised, t.background] {
                expect(ratio(t.text, surface, surface) >= TEXT_CONTRAST, tprint("% text on a surface: %", id, ratio(t.text, surface, surface)));
            }

            bg := t.editor_surface;

            expect(ratio(t.text_muted, bg, bg) >= MUTED_CONTRAST, tprint("% muted text: %", id, ratio(t.text_muted, bg, bg)));
            expect(ratio(t.accent_text, t.accent, t.accent) >= TEXT_CONTRAST, tprint("% text on the accent: %", id, ratio(t.accent_text, t.accent, t.accent)));

            for status: Color.[t.error, t.warning, t.success, t.info] {
                expect(ratio(status, bg, bg) >= CODE_CONTRAST, tprint("% a status colour: %", id, ratio(status, bg, bg)));
            }

            for role: 0..cast(int) Syntax_Role.FORMAT_SPECIFIER {
                color := syntax_color(*t, cast(Syntax_Role) role);

                expect(ratio(color, bg, bg) >= CODE_CONTRAST, tprint("% code role %: %", id, role, ratio(color, bg, bg)));
            }
        }
    } @test

    choosing_a_theme_repaints_the_window :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, null, (data: *void) {
            for column(.{ padding = 10 }) {
                button("Go", .{});
            }
        });
        frame(*ui);

        for bundled_themes() {
            t, found := bundled_theme(it.id);

            expect(found, it.id);
            set_theme(*ui, t);
            frame(*ui);

            expect(painted(*ui, t.surface_raised), it.id);
        }

        light, _ := bundled_theme("catppuccin-latte");
        mocha, _ := bundled_theme("catppuccin-mocha");

        set_theme(*ui, mocha);
        frame(*ui);
        expect(painted(*ui, mocha.surface_raised));
        expect(!painted(*ui, light.surface_raised));

        set_theme(*ui, light);
        frame(*ui);
        expect(painted(*ui, light.surface_raised));
        expect(!painted(*ui, mocha.surface_raised));
    } @test

    painted :: (ui: *UI_State, color: Color) -> bool {
        for ui.draw.cmds if (it.kind == .RECT || it.kind == .GRADIENT) && it.color == color return true;
        return false;
    }
}
