// test: skip_on(.WASM, reason = "a terminal needs a pseudoterminal, which wasm does not have")
#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/Terminal";

cursor_erase_and_attributes :: () {
    g := make_grid(8, 3);

    defer free_grid(*g);
    feed(*g, "abcdef\x1b[1;3H\x1b[31;1;3;4;7mZ\x1b[K");
    text := row_text(*g, 0);

    defer free(text);
    expect_equal(text, "abZ     ");
    c := g.cells[2];

    expect_equal(c.attr.fg, palette(1));
    expect(c.attr.bold && c.attr.italic && c.attr.underline && c.attr.inverse);
    feed(*g, "\x1b[0m\x1b[38;5;196;48;2;1;2;3m!");
    expect_equal(g.cells[3].attr.fg, cast(u32) 0xff0000);
    expect_equal(g.cells[3].attr.bg, cast(u32) 0x010203);
} @test

// An erased or scrolled-in cell keeps the background colour and no text style.
erased_cells_are_plain :: () {
    g := make_grid(4, 2);

    defer free_grid(*g);

    for sequence: string.["\x1b[2J", "\x1b[H\x1b[K", "\x1b[H\x1b[4X", "\x1b[2;1H\n"] {
        feed(*g, "\x1b[0;1;3;4;7;48;2;1;2;3m");
        feed(*g, sequence);

        for x: 0..3 {
            attr := g.cells[(g.y * g.cols) + x].attr;

            expect(!attr.bold && !attr.italic && !attr.underline && !attr.inverse, "% left a style", sequence);
            expect_equal(attr.bg, cast(u32) 0x010203);
        }
    }
} @test

scroll_regions_and_history :: () {
    g := make_grid(4, 4);

    defer free_grid(*g);
    feed(*g, "1111\r\n2222\r\n3333\r\n4444\x1b[2;3r\x1b[3;1H\n");
    expect_equal(g.cells[0].code, cast(u32) #char "1");
    expect_equal(g.cells[4].code, cast(u32) #char "3");
    expect_equal(g.cells[8].code, cast(u32) 32);
    expect_equal(g.cells[12].code, cast(u32) #char "4");
    expect_equal(g.history.count, 0);
    feed(*g, "\x1b[r\x1b[4;1H\n");
    expect_equal(g.history.count, 4);
    expect_equal(g.history[0].code, cast(u32) #char "1");
} @test

alternate_title_and_split_utf8 :: () {
    g := make_grid(8, 2);

    defer free_grid(*g);
    feed(*g, "abc\x1b]2;session\x1b");
    feed(*g, "\\\x1b[?2004h\x1b[?1049h\xe7\x95");
    feed(*g, "\x8c!");
    expect_equal(g.title, "session");
    expect(g.bracketed && g.alternate);
    expect_equal(g.cells[0].code, cast(u32) 0x754c);
    expect_equal(g.cells[0].width, 2);
    expect_equal(g.cells[1].width, 0);
    feed(*g, "\x1b[?1049lZ");
    text := row_text(*g, 0);

    defer free(text);
    expect_equal(text, "abcZ    ");
} @test

insert_delete_and_wide_overwrite :: () {
    g := make_grid(8, 3);

    defer free_grid(*g);
    feed(*g, "abcdef\r\x1b[2C\x1b[2@XY\x1b[P");
    text := row_text(*g, 0);

    defer free(text);
    expect_equal(text, "abXYdef ");
    feed(*g, "\r界\x1b[1;2HZ");
    expect_equal(g.cells[0].code, cast(u32) 32);
    expect_equal(g.cells[1].code, cast(u32) #char "Z");
    feed(*g, "\x1b[2;1Hline2\x1b[3;1Hline3\x1b[2;1H\x1b[L");
    expect_equal(g.cells[8].code, cast(u32) 32);
    expect_equal(g.cells[16].code, cast(u32) #char "l");
    feed(*g, "\x1b[H\x1b[M");
    expect_equal(g.history.count, 0);
} @test

// ECMA-48: inserting or deleting lines leaves the cursor at the start of its line.
insert_and_delete_line_return_the_cursor :: () {
    g := make_grid(8, 3);

    defer free_grid(*g);
    feed(*g, "abc\x1b[L");
    expect_equal(g.x, 0);
    feed(*g, "def\x1b[M");
    expect_equal(g.x, 0);

    // Outside the scroll region both do nothing.
    feed(*g, "\x1b[1;2r\x1b[3;5H\x1b[L");
    expect_equal(g.x, 4);
} @test

// Widths come from the Unicode tables, not hand-written ranges: emoji and fullwidth signs outside
// the old CJK ranges take two cells, combining marks and zero width characters take none.
widths_follow_the_unicode_tables :: () {
    g := make_grid(12, 2);

    defer free_grid(*g);
    feed(*g, "\u231a\uffe0\U0001f1e6a\u0301\u200bb");
    expect_equal(g.cells[0].code, cast(u32) 0x231a);
    expect_equal(g.cells[0].width, 2);
    expect_equal(g.cells[1].width, 0);
    expect_equal(g.cells[2].code, cast(u32) 0xffe0);
    expect_equal(g.cells[2].width, 2);
    expect_equal(g.cells[4].code, cast(u32) 0x1f1e6);
    expect_equal(g.cells[4].width, 2);
    // `a` follows in cell 6; the combining accent and zero width space take no cell of their own.
    expect_equal(g.cells[6].code, cast(u32) #char "a");
    expect_equal(g.cells[7].code, cast(u32) #char "b");
    expect_equal(g.x, 8);
} @test

malformed_and_bounded_sequences :: () {
    g := make_grid(4, 2);

    defer free_grid(*g);
    feed(*g, "\xf0\x80\x80\x80x\xc2y");
    expect_equal(g.cells[0].code, cast(u32) 0xfffd);
    expect_equal(g.cells[2].code, cast(u32) 0xfffd);
    feed(*g, "\x1b[999999999999999999999999H");
    expect_equal(g.y, 1);
    resize_grid(*g, 1, 1);
    feed(*g, "界");
    expect_equal(g.cells[0].width, 1);
} @test

stream_chunk_boundaries_do_not_change_the_snapshot :: () {
    bytes := "ab\x1b[2;3H\x1b[38;2;90;80;70m界é\x1b]0;title\x07\r\nlast";
    whole := make_grid(12, 4);

    defer free_grid(*whole);
    feed(*whole, bytes);

    for split: 0..bytes.count {
        chunked := make_grid(12, 4);

        defer free_grid(*chunked);
        feed(*chunked, slice(bytes, 0, split));
        feed(*chunked, slice(bytes, split, bytes.count - split));

        for i: 0..whole.cells.count - 1 {
            expect_equal(chunked.cells[i].code, whole.cells[i].code);
            expect_equal(chunked.cells[i].attr.fg, whole.cells[i].attr.fg);
            expect_equal(chunked.cells[i].width, whole.cells[i].width);
        }

        expect_equal(chunked.title, whole.title);
        expect_equal(chunked.x, whole.x);
        expect_equal(chunked.y, whole.y);
    }
} @test

history_is_bounded_and_alternate_resize_keeps_primary :: () {
    g := make_grid(4, 2);

    defer free_grid(*g);
    g.history_limit = 2;
    feed(*g, "one\r\ntwo\r\ntri\r\nfour\r\n");
    expect_equal(g.history.count, 8);
    expect_equal(history_cell(*g, 0).code, cast(u32) #char "t");
    visible := g.cells[0].code;

    feed(*g, "\x1b[3J");
    expect_equal(g.history.count, 0);
    expect_equal(g.cells[0].code, visible);
    feed(*g, "\x1b[?1049halt");
    resize_grid(*g, 3, 3);
    feed(*g, "\x1b[?1049l");
    expect_equal(g.cells[0].code, cast(u32) #char "f");
    expect_equal(g.history.count, 0);
    expect(!g.alternate);
} @test

cursor_queries_and_delayed_wrap :: () {
    g := make_grid(4, 2);

    defer free_grid(*g);
    feed(*g, "abcd\x1b[31me\x1b[6n\x1b[5n\x1b[?1h");
    expect_equal(g.cells[4].code, cast(u32) #char "e");
    expect_equal(string.{ g.replies.count, g.replies.data }, "\x1b[2;2R\x1b[0n");
    expect(g.application_cursor);
} @test

cursor_style_follows_decscusr :: () {
    g := make_grid(8, 2);

    defer free_grid(*g);
    expect(g.cursor_shape == .BLOCK && g.cursor_blink, "a new cursor is a blinking block");
    feed(*g, "\x1b[2 q");
    expect(g.cursor_shape == .BLOCK && !g.cursor_blink);
    feed(*g, "\x1b[3 q");
    expect(g.cursor_shape == .UNDERLINE && g.cursor_blink);
    feed(*g, "\x1b[4 q");
    expect(g.cursor_shape == .UNDERLINE && !g.cursor_blink);
    feed(*g, "\x1b[5 q");
    expect(g.cursor_shape == .BAR && g.cursor_blink);
    feed(*g, "\x1b[6 q");
    expect(g.cursor_shape == .BAR && !g.cursor_blink);
    feed(*g, "\x1b[ q");
    expect(g.cursor_shape == .BLOCK && g.cursor_blink, "no parameter is the default");
    feed(*g, "\x1b[9 q");
    expect(g.cursor_shape == .BLOCK && g.cursor_blink, "an unknown style changes nothing");
    feed(*g, "\x1b[?12l");
    expect(!g.cursor_blink);
    feed(*g, "\x1b[?12h");
    expect(g.cursor_blink);
    feed(*g, "ab");
    expect_equal(g.x, 2);
} @test

line_starts :: (cell: Cell, code: u8, loc := #caller_location) {
    expect_equal(cell.code, cast(u32) code, loc = loc);
}

// Ours: a shorter screen keeps the cursor's line and moves the lines above it into the scrollback.
fewer_rows_keep_the_newest_lines_and_the_scrollback :: () {
    g := make_grid(4, 4);

    defer free_grid(*g);
    feed(*g, "1\r\n2\r\n3\r\n4\r\n5\r\n6");
    expect_equal(g.history.count, 2 * 4);

    resize_grid(*g, 4, 2);
    expect_equal(g.y, 1);
    line_starts(g.cells[0], #char "5");
    line_starts(g.cells[4], #char "6");
    expect_equal(g.history.count, 4 * 4);

    for 0..3 line_starts(history_cell(*g, it * 4), cast(u8) (#char "1" + it));

    // Rows below the cursor go first, and the scrollback stays when only the height changes.
    feed(*g, "\x1b[H");
    resize_grid(*g, 4, 1);
    line_starts(g.cells[0], #char "5");
    expect_equal(g.history.count, 4 * 4);
    resize_grid(*g, 4, 5);
    expect_equal(g.history.count, 4 * 4);
} @test

// Ours: the primary screen keeps its lines when the height changes under a full-screen program.
fewer_rows_under_the_alternate_screen_keep_the_primary_lines :: () {
    g := make_grid(4, 3);

    defer free_grid(*g);
    feed(*g, "a\r\nb\r\nc\x1b[?1049hZ");
    resize_grid(*g, 4, 2);
    expect_equal(g.history.count, 4);
    expect_equal(g.history[0].code, cast(u32) #char "a");
    feed(*g, "\x1b[?1049l");
    expect_equal(g.cells[0].code, cast(u32) #char "b");
    expect_equal(g.cells[4].code, cast(u32) #char "c");
    expect_equal(g.y, 1);
} @test

// The first two rows of a 4 by 3 screen after `bytes`, joined by a bar.
two_rows :: (bytes: string) -> string {
    g := make_grid(4, 3);

    defer free_grid(*g);
    feed(*g, bytes);
    first := row_text(*g, 0);
    second := row_text(*g, 1);

    defer free(first);
    defer free(second);

    return tprint("%|%", first, second);
}

controls_that_keep_the_cursor_keep_a_pending_wrap :: () {
    expect_equal(two_rows("abcd\x07e"), "abcd|e   ");
    expect_equal(two_rows("abcd\x00\x0ee"), "abcd|e   ");
    expect_equal(two_rows("abcd\x1b[6ne"), "abcd|e   ");
    expect_equal(two_rows("abcd\x1b[ce"), "abcd|e   ");
} @test

moving_the_cursor_forgets_or_restores_a_pending_wrap :: () {
    // Restored to the top left after a full line: the next character is written there.
    expect_equal(two_rows("\x1b7abcd\x1b8X"), "Xbcd|    ");
    expect_equal(two_rows("\x1b[sabcd\x1b[uX"), "Xbcd|    ");
    // Saved while the wrap was pending: restoring brings it back.
    expect_equal(two_rows("abcd\x1b7\x1b[H\x1b8e"), "abcd|e   ");
    // Reverse index moves up a row and stays in the last column.
    expect_equal(two_rows("\r\nabcd\x1bMX"), "   X|abcd");
    // A reset, and a switch to the alternate screen, start at the top left.
    expect_equal(two_rows("abcd\x1bcX"), "X   |    ");
    expect_equal(two_rows("abcd\x1b[?1049hX"), "X   |    ");
    expect_equal(two_rows("abcd\x1b[?1049h\x1b[?1049le"), "abcd|e   ");
} @test

a_reset_clears_the_modes_a_program_left_behind :: () {
    g := make_grid(4, 2);

    defer free_grid(*g);
    feed(*g, "ab\x1b7\x1b[?1049h\x1b[?25l\x1b[?2004h\x1b[?1h\x1b[5 qzz\x1bc");
    expect(!g.alternate && g.cursor_visible && !g.bracketed && !g.application_cursor);
    expect(g.cursor_shape == .BLOCK && g.cursor_blink);
    expect_equal(two_rows("ab\x1b7\x1bc\x1b8X"), "X   |    ");

    text := row_text(*g, 0);

    defer free(text);
    expect_equal(text, "    ");
} @test

an_unknown_erase_parameter_erases_nothing :: () {
    expect_equal(two_rows("abcd\x1b[5J"), "abcd|    ");
    expect_equal(two_rows("abcd\r\x1b[5K"), "abcd|    ");
} @test

a_scroll_region_past_the_screen_ends_at_its_last_row :: () {
    g := make_grid(4, 4);

    defer free_grid(*g);
    feed(*g, "\x1b[1;2r\x1b[2;99r");
    expect_equal(g.top, 1);
    expect_equal(g.bottom, 3);
} @test

relative_cursor_moves_stop_at_the_scroll_region :: () {
    g := make_grid(4, 6);

    defer free_grid(*g);
    feed(*g, "\x1b[3;4r\x1b[4;1H\x1b[9A");
    expect_equal(g.y, 2);
    feed(*g, "\x1b[9B");
    expect_equal(g.y, 3);
    feed(*g, "\x1b[3;1H\x1b[9F");
    expect_equal(g.y, 2);
    feed(*g, "\x1b[9E");
    expect_equal(g.y, 3);
    // Outside the region the screen's edges are the limit.
    feed(*g, "\x1b[1;1H\x1b[9A");
    expect_equal(g.y, 0);
    feed(*g, "\x1b[6;1H\x1b[9B");
    expect_equal(g.y, 5);
} @test

// The first character of each scrollback row, oldest first.
history_rows :: (g: *Grid) -> string {
    b: String_Builder;

    for 0..g.history.count / g.cols - 1 append(*b, cast(u8) history_cell(g, it * g.cols).code);

    return builder_to_string(*b,, temp);
}

the_scrollback_stays_in_order_when_its_limit_changes :: () {
    g := make_grid(2, 1);

    defer free_grid(*g);
    g.history_limit = 3;
    for 0..4 feed(*g, tprint("\r%\n", it));

    expect_equal(history_rows(*g), "234");
    g.history_limit = 5;
    for 5..6 feed(*g, tprint("\r%\n", it));

    expect_equal(history_rows(*g), "23456");
    feed(*g, "\r7\n");
    expect_equal(history_rows(*g), "34567");
    g.history_limit = 2;
    feed(*g, "\r8\n");
    expect_equal(history_rows(*g), "78");
} @test

closing_a_session_twice_frees_its_queued_input_once :: () {
    session: Session;

    session.grid = make_grid(4, 2);
    send_input(*session, "queued");
    close_session(*session);
    close_session(*session);
    expect_equal(session.pending.count, 0);
} @test

// Whether row `row` of `g` reads `expected`.
expect_row :: (g: *Grid, row: int, expected: string) {
    text := row_text(g, row);

    defer free(text);
    expect_equal(text, expected);
}

// Ours: REP (ECMA-48 CSI b) writes the graphic character before it again, as far as the screen holds.
repeat_writes_the_preceding_character_again :: () {
    g := make_grid(8, 3);

    defer free_grid(*g);
    feed(*g, "a\x1b[3b|\x1b[b");
    expect_row(*g, 0, "aaaa||  ");

    // Nothing to repeat after a control or at the start.
    feed(*g, "\x1bc\x1b[5bx\r\x1b[2b\x1b[31m\x1b[2b");
    expect_row(*g, 0, "x       ");

    // It wraps as printing does, a pending wrap included.
    feed(*g, "\x1bc12345678\x1b[2b");
    expect_row(*g, 0, "12345678");
    expect_row(*g, 1, "88      ");

    // A huge count writes one screenful at most.
    feed(*g, "\x1bcz\x1b[999999999b");
    expect(g.history.count <= 8, tprint("% cells of history", g.history.count));
    expect_row(*g, 2, "z       ");
} @test

// Ours: CBT (ECMA-48 CSI Z) moves back by tab stops, every eight columns.
back_tab_returns_to_earlier_stops :: () {
    g := make_grid(40, 1);

    defer free_grid(*g);
    feed(*g, "\x1b[1;20H\x1b[Z");
    expect_equal(g.x, 16);
    feed(*g, "\x1b[Z");
    expect_equal(g.x, 8);
    feed(*g, "\x1b[1;30H\x1b[2Z");
    expect_equal(g.x, 16);
    feed(*g, "\x1b[99Z");
    expect_equal(g.x, 0);
} @test

// Ours: the DEC special graphics set, designated by ESC ( 0 or ESC ) 0 and shifted in by SO, draws lines.
line_drawing_characters_are_drawn :: () {
    g := make_grid(8, 3);

    defer free_grid(*g);
    feed(*g, "\x1b(0lqk x\x1b(Blqk");
    expect_row(*g, 0, "┌─┐ │lqk");
    feed(*g, "\r\n\x1b)0q\x0eq\x0fq\x0eAm");
    expect_row(*g, 1, "q─qA└   ");

    // The saved cursor keeps the sets; a reset returns both to ASCII.
    feed(*g, "\x0f\r\n\x1b(0\x1b7\x1b(Bq\x1b8q");
    expect_row(*g, 2, "─       ");
    feed(*g, "\x1bcq\x0eq");
    expect_row(*g, 0, "qq      ");
} @test

// Ours: HTS, TBC and CHT (ECMA-48 ESC H, CSI g and CSI I) set, clear and use tab stops.
tab_stops_can_be_set_and_cleared :: () {
    g := make_grid(20, 1);

    defer free_grid(*g);
    feed(*g, "\x1b[1;4H\x1bH\r\t");
    expect_equal(g.x, 3);
    feed(*g, "\t");
    expect_equal(g.x, 8);
    feed(*g, "\r\x1b[3I");
    expect_equal(g.x, 16);
    feed(*g, "\x1b[2Z");
    expect_equal(g.x, 3);

    // The stop under the cursor, then all of them. A wider screen has the usual ones in its new columns.
    feed(*g, "\x1b[g\r\t");
    expect_equal(g.x, 8);
    feed(*g, "\x1b[3g\r\t");
    expect_equal(g.x, 19);
    resize_grid(*g, 30, 1);
    feed(*g, "\r\t");
    expect_equal(g.x, 24);
    feed(*g, "\x1bc\t");
    expect_equal(g.x, 8);
} @test

// Ours: IRM (ECMA-48 CSI 4 h) makes a character move the rest of its line right, wide characters whole.
insert_mode_moves_the_line :: () {
    g := make_grid(6, 1);

    defer free_grid(*g);
    feed(*g, "abcd\r\x1b[4hXY");
    expect_row(*g, 0, "XYabcd");
    feed(*g, "\x1b[4lZ");
    expect_row(*g, 0, "XYZbcd");
    feed(*g, "\x1b[1;1H\x1b[4h世");
    expect_row(*g, 0, "世XYZb");
} @test

// Ours: DECAWM (CSI ? 7 l) keeps writing in the last column.
without_autowrap_the_last_column_is_overwritten :: () {
    g := make_grid(4, 2);

    defer free_grid(*g);
    feed(*g, "\x1b[?7labcdef");
    expect_row(*g, 0, "abcf");
    expect_row(*g, 1, "    ");
    feed(*g, "世");
    expect_row(*g, 0, "ab世");
    feed(*g, "\x1b[?7h\rabcdef");
    expect_row(*g, 1, "ef  ");
} @test

// Ours: DECSC (ESC 7) keeps the colours and styles with the cursor.
a_saved_cursor_keeps_its_style :: () {
    g := make_grid(4, 1);

    defer free_grid(*g);
    feed(*g, "\x1b[1;31m\x1b7\x1b[0m\x1b8a\x1b[0mb");
    expect(g.cells[0].attr.bold && !g.cells[1].attr.bold);
    expect(g.cells[0].attr.fg != g.cells[1].attr.fg);
} @test
