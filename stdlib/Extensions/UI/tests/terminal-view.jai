// The terminal widget: it paints a session's cells, selects, copies, pastes and sends keys.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Input";
    #import "Extensions/Font";
    Term :: #import "Extensions/Terminal";

    copied: string;

    record_copy :: (text: string) {
        free(copied);
        copied = copy_string(text);
    }

    selection_clipboard_and_keys :: () {
        session: Term.Session;

        session.grid = Term.make_grid(12, 3);
        defer Term.close_session(*session);
        Term.feed(*session.grid, "hello world");

        ui := headless(.{ width = 150, height = 90 });

        defer free(*ui);
        ui.hooks.clipboard_set = record_copy;
        ui.hooks.clipboard_get = () -> string {
            return "paste\nline";
        };

        defer {
            free(copied);
            copied = "";
        }

        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(*ui);
        frame(*ui);

        node := find_label(*ui, "terminal");
        size := terminal_cell_size(node);

        assert(node != null);
        pad := default_theme().padding * 1.25;

        send_mouse_move(*ui, node.rect.x + pad + 1, node.rect.y + pad + 2);
        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_move(*ui, node.rect.x + pad + size.x * 4 + 1, node.rect.y + pad + 2);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        mods: Modifiers;
        #if OS == .MACOS mods.super = true;
        else {
            mods.ctrl = true;
            mods.shift = true;
        }

        send_key(*ui, cast(Key_Code) #char "C", mods);
        frame(*ui);
        expect_equal(copied, "hello");

        session.grid.bracketed = true;
        send_key(*ui, cast(Key_Code) #char "V", mods);
        frame(*ui);
        expect_equal(string.{ session.pending.count, session.pending.data }, "\x1b[200~paste\nline\x1b[201~");

        session.pending.count = 0;
        send_key(*ui, cast(Key_Code) #char "C", .{ ctrl = true });
        send_key(*ui, .ARROW_UP);
        send_key(*ui, .ENTER);
        frame(*ui);
        expect_equal(string.{ session.pending.count, session.pending.data }, "\x03\x1b[A\r");
    } @test

    styled_cells_render_from_the_glyph_cache :: () {
        session: Term.Session;

        session.grid = Term.make_grid(4, 2);
        defer Term.close_session(*session);
        Term.feed(*session.grid, "\x1b[1;3;4;7mA");

        ui := headless(.{ width = 120, height = 90, system_fonts = true });

        defer free(*ui);
        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s);
        });
        frame(*ui);

        glyphs := 0;
        for ui.draw.cmds if it.kind == .GLYPH glyphs += 1;

        expect(glyphs > 2, "synthetic italic and bold emit glyph strips");

        node := find_label(*ui, "terminal");
        size := terminal_cell_size(node);
        seen := false;

        // Cell backgrounds must precede every terminal glyph, including a wide glyph's trailing cell.
        for ui.draw.cmds {
            if it.rect.y < node.rect.y continue;
            if it.kind == .GLYPH seen = true;
            if seen && it.kind == .RECT && it.rect.h == size.y expect(false, "a cell background would erase an earlier glyph");
        }

        text := Term.selected_text(*session);

        defer free(text.data);
        expect_equal(text, "");
    } @test

    colours_come_from_the_theme_and_cells_sit_inside_the_padding :: () {
        session: Term.Session;

        session.grid = Term.make_grid(4, 2);
        defer Term.close_session(*session);
        Term.feed(*session.grid, "\x1b[31mR\x1b[0m\x1b[44m ");

        ui := headless(.{ width = 120, height = 90, system_fonts = true });

        defer free(*ui);
        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(*ui);

        node := find_label(*ui, "terminal");
        theme := default_theme();
        size := terminal_cell_size(node);
        panel_cells := 0;
        blue_cells := 0;
        reds := 0;
        leftmost := node.rect.x + node.rect.w;

        for ui.draw.cmds {
            if it.kind == .RECT && it.rect.y >= node.rect.y && it.rect.h == size.y {
                leftmost = min(leftmost, it.rect.x);

                if it.color == theme.panel panel_cells += 1;
                if it.color == theme.accent blue_cells += 1;
            }

            if it.kind == .GLYPH && it.color == theme.error reds += 1;
        }

        // The default background is the panel's own and is not painted again; a cell with another background is, in the
        // theme's colour for it. A red letter is the theme's red, and the first painted cell starts a padding in from the edge.
        expect_equal(panel_cells, 0);
        expect_equal(blue_cells, 1);
        expect(reds >= 1);
        expect(leftmost >= node.rect.x + theme.padding);
    } @test
}
