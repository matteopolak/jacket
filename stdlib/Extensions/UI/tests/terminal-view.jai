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

    a_selection_stays_on_its_text_as_output_arrives :: () {
        session: Term.Session;

        session.grid = Term.make_grid(12, 3);
        defer Term.close_session(*session);
        Term.feed(*session.grid, "one\r\ntwo\r\nthree");

        // The first two rows, to the end of each.
        session.selection_start = Term.shown_cell(*session, 0);
        session.selection_end = Term.shown_cell(*session, 23);

        expect_selected :: (session: *Term.Session, want: string) {
            text := Term.selected_text(session);

            defer free(text);
            expect_equal(text, want);
        }

        // Trailing blanks of a row are not part of the text.
        expect_selected(*session, "one\ntwo");

        Term.feed(*session.grid, "\r\nfour\r\nfive");
        expect_selected(*session, "one\ntwo");
        require(Term.scroll_view(*session, 2));
        expect_selected(*session, "one\ntwo");
    } @test

    // Whether the line under text an input method is composing is drawn.
    marked_underline :: (ui: *UI_State) -> bool {
        for ui.draw.cmds if it.kind == .RECT && it.color == default_theme().accent && it.rect.h == 1 return true;

        return false;
    }

    an_input_method_shows_its_text_at_the_cursor_and_sends_what_it_commits :: () {
        session: Term.Session;
        ui: UI_State;

        selection_fixture(*session, *ui);
        defer free(*ui);
        defer Term.close_session(*session);

        x, y := cell_point(*ui, 0);

        send_mouse_move(*ui, x, y);
        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);
        expect(ui.ime_active);

        send_composition(*ui, "かな");
        frame(*ui);
        expect_equal(session.pending.count, 0);
        expect(marked_underline(*ui));
        expect(ui.ime_rect.h > 0);

        send_composition(*ui, "仮名", commit = true);
        frame(*ui);
        expect_equal(string.{ session.pending.count, session.pending.data }, "仮名");
        expect(!marked_underline(*ui));

        send_composition(*ui, "か");
        frame(*ui);
        expect(marked_underline(*ui));
        send_composition(*ui, "", cancel = true);
        frame(*ui);
        expect_equal(string.{ session.pending.count, session.pending.data }, "仮名");
        expect(!marked_underline(*ui));
    } @test

    a_drag_ends_when_the_grid_shrinks_under_it :: () {
        session: Term.Session;

        session.grid = Term.make_grid(80, 24);
        defer Term.close_session(*session);
        ui := headless(.{ width = 700, height = 500 });

        defer free(*ui);
        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(*ui);
        frame(*ui);

        node := find_label(*ui, "terminal");

        send_mouse_move(*ui, node.rect.x + node.rect.w - 30, node.rect.y + node.rect.h - 30);
        send_mouse_down(*ui);
        frame(*ui);
        // The press was on a cell that the smaller grid does not have.
        require(Term.resize(*session, 10, 3));
        send_mouse_move(*ui, node.rect.x + 20, node.rect.y + 20);
        frame(*ui);

        text := Term.selected_text(*session);

        defer free(text);
        expect_equal(text, "");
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

    // Mounts a 12 by 3 terminal showing "hello world" and returns the point at the middle of cell `column` on the first row.
    selection_fixture :: (session: *Term.Session, ui: *UI_State) {
        session.grid = Term.make_grid(12, 3);
        Term.feed(*session.grid, "hello world");

        ui.* = headless(.{ width = 150, height = 90 });
        mount(ui, session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(ui);
        frame(ui);
    }

    cell_point :: (ui: *UI_State, column: int) -> x: float, y: float {
        node := find_label(ui, "terminal");
        size := terminal_cell_size(node);
        pad := default_theme().padding * 1.25;

        return node.rect.x + pad + size.x * (column + 0.5), node.rect.y + pad + size.y * 0.5;
    }

    a_click_selects_nothing_and_clears_the_selection :: () {
        session: Term.Session;
        ui: UI_State;

        selection_fixture(*session, *ui);
        defer free(*ui);
        defer Term.close_session(*session);

        x0, y := cell_point(*ui, 0);
        x4, _ := cell_point(*ui, 4);

        send_mouse_move(*ui, x0, y);
        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_move(*ui, x4, y);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        text := Term.selected_text(*session);

        defer free(text.data);
        expect_equal(text, "hello");

        // A press and release in one cell leaves no selection, and drops the one before it.
        x2, _ := cell_point(*ui, 2);

        send_mouse_move(*ui, x2, y);
        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_move(*ui, x2 + 1, y);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        none := Term.selected_text(*session);

        defer free(none.data);
        expect_equal(none, "");
        expect_equal(session.selection_start, -1);
    } @test

    a_double_click_selects_a_word_and_a_triple_click_the_row :: () {
        session: Term.Session;
        ui: UI_State;

        selection_fixture(*session, *ui);
        defer free(*ui);
        defer Term.close_session(*session);

        x7, y := cell_point(*ui, 7);

        send_mouse_move(*ui, x7, y);

        for 1..2 {
            send_mouse_down(*ui);
            frame(*ui);
            send_mouse_up(*ui);
            frame(*ui);
        }

        word := Term.selected_text(*session);

        defer free(word.data);
        expect_equal(word, "world");

        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        row := Term.selected_text(*session);

        defer free(row.data);
        expect_equal(row, "hello world"); // without the blank cell that ends the row
    } @test

    the_terminal_scrolls_rows_and_keeps_small_deltas :: () {
        session: Term.Session;
        session.grid = Term.make_grid(12, 4);
        defer Term.close_session(*session);

        for 0..39 Term.feed(*session.grid, tprint("row %\r\n", it));

        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(*ui);
        frame(*ui);

        node := find_label(*ui, "terminal");
        size := terminal_cell_size(node);

        send_mouse_move(*ui, node.rect.x + 20, node.rect.y + 20);
        send_wheel(*ui, 0, -1);
        frame(*ui);
        expect_equal(session.view_back, 3);

        // A trackpad's small deltas add up to a row instead of being dropped.
        for 1..4 send_scroll(*ui, 0, size.y / 4);

        frame(*ui);
        expect_equal(session.view_back, 2);
    } @test

    a_quiet_shell_is_polled_less_often_until_the_user_types :: () {
        session: Term.Session;
        session.grid = Term.make_grid(12, 4);
        Term.feed(*session.grid, "\x1b[2 q"); // a steady cursor has no blink timer, so only the polling wakes the UI
        defer Term.close_session(*session);

        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15 });
        });
        frame(*ui);

        for 1..12 {
            ui.now = next_wake(*ui);
            frame(*ui);
        }

        expect(next_wake(*ui) - ui.now >= 0.2, "a shell with nothing to say is asked about four times a second at most");

        send_mouse_move(*ui, 20, 20);
        click(*ui, find_label(*ui, "terminal"));
        send_text(*ui, "a");
        frame(*ui);
        expect(next_wake(*ui) - ui.now < 0.02, "typing is answered at once");
    } @test

    // Mounts a 12 by 2 terminal that shows "ab" and has the cursor after it.
    fixture_focus: bool;

    cursor_fixture :: (session: *Term.Session, ui: *UI_State, focus: bool) {
        session.grid = Term.make_grid(12, 2);
        Term.feed(*session.grid, "ab");
        fixture_focus = focus;

        ui.* = headless(.{ width = 200, height = 100, system_fonts = true });
        mount(ui, session, (s: *Term.Session) {
            terminal_view(s, .{ font_size = 15, focus = fixture_focus });
        });
        frame(ui);
        frame(ui);

        // The first look at the shell sizes the screen and restarts the blink; start counting after it.
        ui.now += 0.02;
        frame(ui);
        frame(ui);
    }

    // The cursor's solid block as drawn, or a null rect when there is none.
    cursor_block :: (ui: *UI_State, outline: bool) -> UI_Rect {
        size := terminal_cell_size(find_label(ui, "terminal"));
        caret := default_theme().caret;

        for ui.draw.cmds {
            if it.kind != .RECT || it.color != caret && !outline continue;
            if outline && (it.border <= 0 || it.border_color != caret) continue;
            if !outline && it.border > 0 continue;
            if abs(it.rect.w - size.x) <= 1 && abs(it.rect.h - size.y) <= 1 return it.rect;
        }

        return .{};
    }

    // Moves the clock on and lets the blink timer and the repaint it asks for run.
    let_time_pass :: (ui: *UI_State, seconds: float64) {
        ui.now += seconds;
        frame(ui);
        frame(ui);

    }

    a_focused_cursor_is_a_blinking_block_that_restarts_on_typing :: () {
        session: Term.Session;
        ui: UI_State;

        cursor_fixture(*session, *ui, true);
        defer free(*ui);
        defer Term.close_session(*session);

        expect(cursor_block(*ui, false).w > 0, "the cursor is a solid block at first");

        let_time_pass(*ui, 0.3);
        expect(cursor_block(*ui, false).w > 0, "and stays solid for a while");
        let_time_pass(*ui, 0.3);
        expect(cursor_block(*ui, false).w == 0, "then goes out");
        let_time_pass(*ui, 0.55);
        expect(cursor_block(*ui, false).w > 0, "and comes back");
        let_time_pass(*ui, 0.55);
        expect(cursor_block(*ui, false).w == 0);

        send_text(*ui, "x");
        frame(*ui);
        expect(cursor_block(*ui, false).w > 0, "typing makes it solid at once");

        let_time_pass(*ui, 0.3);
        expect(cursor_block(*ui, false).w > 0, "and the blink starts over");

        // Output from the shell does the same.
        let_time_pass(*ui, 0.3);
        expect(cursor_block(*ui, false).w == 0);
        Term.feed(*session.grid, "c");
        terminal_changed(find_label(*ui, "terminal"));
        frame(*ui);
        expect(cursor_block(*ui, false).w > 0, "output makes it solid");
    } @test

    the_block_inverts_the_glyph_under_it :: () {
        session: Term.Session;
        ui: UI_State;

        cursor_fixture(*session, *ui, true);
        defer free(*ui);
        defer Term.close_session(*session);

        // Put the cursor on the "a".
        Term.feed(*session.grid, "\x1b[1;1H");
        terminal_changed(find_label(*ui, "terminal"));
        frame(*ui);

        block := cursor_block(*ui, false);
        t := default_theme();
        found := false;

        require(block.w > 0);

        for ui.draw.cmds {
            if it.kind == .GLYPH && it.rect.x >= block.x && it.rect.x < block.x + block.w {
                found = true;
                expect(it.color == t.panel, "the glyph is drawn in the background colour");
            }
        }

        expect(found, "the glyph under the cursor is still drawn");
    } @test

    an_unfocused_cursor_is_a_hollow_block_that_does_not_blink :: () {
        session: Term.Session;
        ui: UI_State;

        cursor_fixture(*session, *ui, false);
        defer free(*ui);
        defer Term.close_session(*session);

        expect(cursor_block(*ui, true).w > 0, "an outline of a block");
        expect(cursor_block(*ui, false).w == 0, "and no solid one");

        let_time_pass(*ui, 0.6);
        expect(cursor_block(*ui, true).w > 0, "it does not blink");
        let_time_pass(*ui, 0.6);
        expect(cursor_block(*ui, true).w > 0);

        // Only the shell is polled: the blink timer is not armed, so an unfocused terminal costs nothing more.
        focused: UI_State;
        focused_session: Term.Session;

        cursor_fixture(*focused_session, *focused, true);
        defer free(*focused);
        defer Term.close_session(*focused_session);
        expect(focused.timers.count == ui.timers.count + 1, "a focused blinking cursor arms one timer");
    } @test

    decscusr_changes_the_drawn_shape_and_a_steady_cursor_does_not_blink :: () {
        session: Term.Session;
        ui: UI_State;

        cursor_fixture(*session, *ui, true);
        defer free(*ui);
        defer Term.close_session(*session);

        size := terminal_cell_size(find_label(*ui, "terminal"));

        Term.feed(*session.grid, "\x1b[6 q"); // a steady bar
        terminal_changed(find_label(*ui, "terminal"));
        let_time_pass(*ui, 0.01);

        caret := default_theme().caret;
        bar := false;

        for ui.draw.cmds if it.kind == .RECT && it.color == caret && it.rect.w <= 3 && abs(it.rect.h - size.y) <= 1 bar = true;

        expect(bar, "a bar the height of a cell");
        let_time_pass(*ui, 0.6);

        bar = false;

        for ui.draw.cmds if it.kind == .RECT && it.color == caret && it.rect.w <= 3 && abs(it.rect.h - size.y) <= 1 bar = true;

        expect(bar, "a steady cursor stays on");

        Term.feed(*session.grid, "\x1b[4 q"); // a steady underline
        terminal_changed(find_label(*ui, "terminal"));
        let_time_pass(*ui, 0.01);

        underline := false;

        for ui.draw.cmds if it.kind == .RECT && it.color == caret && it.rect.h <= 3 && abs(it.rect.w - size.x) <= 1 underline = true;

        expect(underline, "an underline the width of a cell");
    } @test
}

#if OS != .WASM && OS != .MACOS {
    altgr_sends_only_the_typed_character :: () {
        session: Term.Session;

        session.grid = Term.make_grid(12, 3);
        defer Term.close_session(*session);
        ui := headless(.{ width = 150, height = 90 });

        defer free(*ui);
        mount(*ui, *session, (s: *Term.Session) {
            terminal_view(s);
        });
        frame(*ui);
        send_key(*ui, cast(Key_Code) #char "Q", .{ ctrl = true, alt = true });
        send_text(*ui, "@");
        frame(*ui);
        expect_equal(string.{ session.pending.count, session.pending.data }, "@");
    } @test
}
