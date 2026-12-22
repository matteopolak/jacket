// Ours: the named colour roles of a theme: surfaces, terminal colours and code colours, their defaults, and where the widgets read them.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Terminal";
    #import "Extensions/Color";

    every_built_in_theme_sets_every_colour :: () {
        for mode: Theme_Mode.[.DARK, .LIGHT, .MIDNIGHT, .HIGH_CONTRAST] {
            t := default_theme(mode);
            info := cast(*Type_Info_Struct) type_info(Theme);
            colours := 0;

            for info.members {
                if it.type != type_info(Color) continue;

                colours += 1;
                value := <<cast(*Color) (cast(*u8) *t + it.offset_in_bytes);
                expect(value.a > 0, tprint("% of mode % is unset", it.name, mode));
            }

            expect(colours >= 50);
        }
    } @test

    the_type_scale_steps_up_from_caption_to_title :: () {
        for mode: Theme_Mode.[.DARK, .LIGHT, .MIDNIGHT, .HIGH_CONTRAST] {
            t := default_theme(mode);

            expect(t.caption_size < t.font_size, tprint("%", mode));
            expect(t.font_size < t.title_size, tprint("%", mode));
        }

        scaled := scaled_theme(default_theme(), 2);

        expect_equal(scaled.caption_size, 2 * default_theme().caption_size);
        expect_equal(scaled.title_size, 2 * default_theme().title_size);
    } @test

    emphasis_roles_derive_from_the_text_and_accent :: () {
        t := default_theme(.MIDNIGHT);

        expect(luminance(t.text_strong) > luminance(t.text));
        expect(luminance(t.text_secondary) < luminance(t.text) && luminance(t.text_secondary) > luminance(t.text_muted));
        expect_equal(t.accent_soft.r, t.accent.r);
        expect(t.accent_soft.a < 0.5);

        light := default_theme(.LIGHT);

        expect(luminance(light.text_strong) < luminance(light.text));
    } @test

    the_jacket_accent_is_restrained :: () {
        for mode: Theme_Mode.[.DARK, .LIGHT] {
            t := default_theme(mode);
            // Colours are linear; saturation is judged on the gamma-encoded values a picker shows.
            r := pow(t.accent.r, 1.0 / 2.2);
            g := pow(t.accent.g, 1.0 / 2.2);
            b := pow(t.accent.b, 1.0 / 2.2);
            high := max(r, max(g, b));
            low := min(r, min(g, b));

            // Blue-leaning but desaturated: the earlier bright blues were 0.55 and 0.80.
            expect(b == high, tprint("% accent is blue", mode));
            expect((high - low) / high < 0.5, tprint("% accent saturation %", mode, (high - low) / high));
            expect(t.accent.a > 0 && t.selection.a < 0.5, tprint("%", mode));
            expect_equal(t.selection.b, t.accent.b);
        }
    } @test

    unset_roles_follow_the_colours_they_derive_from :: () {
        t := default_theme(.DARK);

        expect_equal(t.info, t.accent);
        expect_equal(t.sidebar, t.surface);
        expect_equal(t.editor_surface, t.background);
        expect_equal(t.ansi_red, t.error);
        expect_equal(t.ansi_white, t.text);
        expect_equal(t.syntax_variable, t.text);
        expect_equal(t.syntax_property, t.syntax_variable);
        expect_equal(t.syntax_enum_member, t.syntax_constant);
        expect_equal(t.syntax_namespace, t.syntax_type);

        light := default_theme(.LIGHT);

        expect(light.syntax_comment != t.syntax_comment);
    } @test

    code_roles_read_from_the_theme :: () {
        t := default_theme();

        t.syntax_keyword = rgb(1, 2, 3);
        t.syntax_format_specifier = rgb(4, 5, 6);
        expect_equal(syntax_color(*t, .KEYWORD), rgb(1, 2, 3));
        expect_equal(syntax_color(*t, .FORMAT_SPECIFIER), rgb(4, 5, 6));
        expect_equal(syntax_color(*t, .NUMBER), t.syntax_number);
    } @test

    semantic_tokens_map_to_roles :: () {
        types := string.["keyword", "string", "number", "variable", "function", "type", "property", "parameter", "macro", "operator", "namespace", "typeParameter", "enumMember", "decorator", "formatSpecifier"];
        seen: [Syntax_Role.FORMAT_SPECIFIER + 1] bool;

        for types {
            role, known := syntax_role(it);

            expect(known, it);
            seen[role] = true;
        }

        // Each role the server can send is reached, and the lexical ones are not.
        for seen {
            lexical := it_index == cast(int) Syntax_Role.CONSTANT || it_index == cast(int) Syntax_Role.COMMENT || it_index == cast(int) Syntax_Role.DIRECTIVE || it_index == cast(int) Syntax_Role.PUNCTUATION;
            expect(it != lexical, tprint("role %", it_index));
        }

        role, known := syntax_role("variable", .READONLY | .DECLARATION);

        expect(known && role == .CONSTANT);

        role, known = syntax_role("function", .MACRO);
        expect(known && role == .MACRO);

        role, known = syntax_role("function", .DEPRECATED);
        expect(known && role == .FUNCTION);

        _, known = syntax_role("lifetime");
        expect(!known);
    } @test

    roles_survive_json_and_scaling :: () {
        t := default_theme();

        t.syntax_string = rgb(10, 20, 30);
        t.ansi_bright_cyan = rgb(40, 50, 60);
        t.panel = rgb(70, 80, 90);

        text := theme_to_json(t);

        defer free(text);

        loaded, error := theme_from_json(text);

        expect_equal(error, "");
        expect_equal(loaded.syntax_string, rgb(10, 20, 30));
        expect_equal(loaded.ansi_bright_cyan, rgb(40, 50, 60));
        expect_equal(loaded.panel, rgb(70, 80, 90));
        expect_equal(loaded.panel_radius, t.panel_radius);

        bigger := scaled_theme(t, 2);

        expect_equal(bigger.panel_radius, 2 * t.panel_radius);
        expect_equal(bigger.panel_gap, 2 * t.panel_gap);
    } @test

    terminal_cells_use_the_ansi_roles :: () {
        session: Session;

        session.grid = make_grid(4, 2);
        defer close_session(*session);
        feed(*session.grid, "\x1b[31mR\x1b[104mB");

        ui := headless(.{ width = 120, height = 90, system_fonts = true });

        defer free(*ui);

        t := default_theme();

        t.ansi_red = rgb(250, 10, 20);
        t.ansi_bright_blue = rgb(10, 20, 250);
        t.panel = rgb(30, 31, 32);
        set_theme(*ui, t);

        mount(*ui, *session, (s: *Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(*ui);

        panel := 0;
        blue := 0;
        red := 0;

        for ui.draw.cmds {
            if it.kind == .RECT && it.color == t.panel panel += 1;
            if it.kind == .RECT && it.color == t.ansi_bright_blue blue += 1;
            if it.kind == .GLYPH && it.color == t.ansi_red red += 1;
        }

        // The default background is the panel's own, so the view leaves it to the panel instead of painting it again.
        expect_equal(panel, 0);
        expect(blue == 1);
        expect(red >= 1);
    } @test

    text_editors_sit_on_the_editor_surface :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        t := default_theme();

        t.editor_surface = rgb(12, 34, 56);
        set_theme(*ui, t);

        edit: Text_Edit;

        defer free(*edit);

        mount(*ui, *edit, (edit: *Text_Edit) {
            text_editor(edit);
        });
        frame(*ui);

        found := false;

        for ui.draw.cmds if it.kind == .RECT && it.color == t.editor_surface found = true;

        expect(found);
    } @test

    surfaces_follow_the_window_the_editor_shares :: () {
        t := default_theme();

        // The window, the editor and the bars share the darkest colour; the sidebar and the panels are one step lighter.
        expect_equal(t.editor_surface, t.background);
        expect_equal(t.panel, t.sidebar);
        expect(luminance_of(t.sidebar) > luminance_of(t.background));
        expect(t.panel_outline.a > 0 && t.panel_outline.a < 0.3);

        for id: string.["catppuccin-mocha", "nord", "gruvbox-dark", "catppuccin-latte", "solarized-light"] {
            theme, found := bundled_theme(id);

            require(found);
            expect_equal(theme.editor_surface, theme.background);
            expect(theme.panel == theme.sidebar && theme.sidebar != theme.background);
        }
    } @test

    luminance_of :: (c: Color) -> float {
        return 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    }
}
