#scope_module

#scope_export

// Runs the bytes a program wrote through the escape sequence parser, drawing them on `g`. A sequence may be split
// across calls.
//
// ```jai
// #import "Extensions/Terminal";
//
// g := make_grid(6, 1);
// defer free_grid(*g);
// feed(*g, "ab\x1b[1;1HX");
// assert(g.cells[0].code == 88 && g.cells[1].code == 98); // X and b
// ```
feed :: (g: *Grid, bytes: string) {
    Vt.vt_feed(*g.parser, bytes, terminal_action, g);
}

#scope_module

// Bits of `Grid.charsets`: which of G0 and G1 hold the DEC special graphics set, and whether SO has G1 in use.
G0_LINES :: 1;
G1_LINES :: 2;
SHIFTED_OUT :: 4;

// The special graphics set of the VT100, from 0x5F: what each byte draws in place of ASCII.
LINE_DRAWING :: u32.[
    0x20, 0x25C6, 0x2592, 0x2409, 0x240C, 0x240D, 0x240A, 0xB0, 0xB1, 0x2424, 0x240B, 0x2518, 0x2510, 0x250C, 0x2514, 0x253C,
    0x23BA, 0x23BB, 0x2500, 0x23BC, 0x23BD, 0x251C, 0x2524, 0x2534, 0x252C, 0x2502, 0x2264, 0x2265, 0x3C0, 0x2260, 0xA3, 0xB7,
];

graphic :: (g: *Grid, code: u32) -> u32 {
    set := ifx g.charsets & SHIFTED_OUT then G1_LINES else G0_LINES;

    if g.charsets & set && code >= 0x5F && code <= 0x7E return LINE_DRAWING[code - 0x5F];

    return code;
}

terminal_action :: (data: *void, action: Vt.Vt_Action) {
    g := cast(*Grid) data;

    if action.kind == .PRINT {
        put_code(g, graphic(g, action.code));
        return;
    }

    // Only a graphic character just written can be repeated.
    repeated := g.last_graphic;

    g.last_graphic = 0;

    byte := cast(u8) action.code;

    if action.kind == .EXECUTE {
        if byte == 8 g.x = max(0, g.x - 1);
        if byte == 9 g.x = tab_stop_after(g, 1);
        if byte == 10 || byte == 11 || byte == 12 linefeed(g);
        if byte == 13 g.x = 0;
        if byte == 14 g.charsets |= SHIFTED_OUT;
        if byte == 15 g.charsets &= ~cast(u8) SHIFTED_OUT;

        // Only a control that places the cursor forgets a wrap; a bell or a NUL after a full line does not.
        if byte >= 8 && byte <= 13 g.wrap_pending = false;
    } else if action.kind == .CSI_DISPATCH {
        if action.intermediates == " " {
            if byte == #char "q" && action.private_marker == 0 set_cursor_style(g, ifx action.params.count > 0 then action.params[0].value else 0);
            return;
        }

        if action.intermediates.count != 0 return;

        g.params = .{};
        g.param_count = 0;

        for action.params {
            if it.subparam return; // The grid supports semicolon SGR only.
            g.params[g.param_count] = it.value;
            g.param_count += 1;
        }

        if action.private_marker != 0 && action.private_marker != #char "?" return;

        g.private_mode = action.private_marker == #char "?";
        csi(g, byte, repeated);
    } else if action.kind == .OSC_DISPATCH {
        if action.osc.count < 2 return;
        if action.osc[0] != "0" && action.osc[0] != "2" return;

        // Preserve semicolons in window titles; fields borrow one contiguous OSC buffer.
        first := action.osc[1];
        last := action.osc[action.osc.count - 1];

        free(g.title);
        g.title = copy_string(string.{ last.data + last.count - first.data, first.data });
    } else if action.kind == .ESC_DISPATCH {
        // ESC ( and ESC ) designate G0 and G1: 0 is the line drawing set, any other one reads as ASCII.
        if action.intermediates == "(" || action.intermediates == ")" {
            set := cast(u8) (ifx action.intermediates == "(" then G0_LINES else G1_LINES);

            if byte == #char "0" g.charsets |= set;
            else g.charsets &= ~set;
        }

        if action.intermediates.count != 0 return;

        if byte == #char "7" {
            save_cursor(g);
        } else if byte == #char "8" {
            restore_cursor(g);
        } else if byte == #char "D" {
            linefeed(g);
        } else if byte == #char "E" {
            g.x = 0;
            linefeed(g);
        } else if byte == #char "H" {
            g.tab_stops[g.x] = true;
        } else if byte == #char "M" {
            g.wrap_pending = false;
            if g.y == g.top scroll_down(g);
            else g.y = max(0, g.y - 1);
        } else if byte == #char "c" {
            reset_screen(g);
        }
    }
}

save_cursor :: (g: *Grid) {
    g.save_x = g.x;
    g.save_y = g.y;
    g.save_wrap = g.wrap_pending;
    g.save_charsets = g.charsets;
    g.save_attr = g.attr;
}

restore_cursor :: (g: *Grid) {
    g.x = min(g.save_x, g.cols - 1);
    g.y = min(g.save_y, g.rows - 1);
    g.wrap_pending = g.save_wrap;
    g.charsets = g.save_charsets;
    g.attr = g.save_attr;
}

// RIS: both screens blank, and everything a program can set back to how a new grid has it. The scrollback,
// the title and the queued replies stay.
reset_screen :: (g: *Grid) {
    if g.alternate swap(*g.cells, *g.saved);

    g.alternate = false;
    g.bracketed = false;
    g.application_cursor = false;
    g.cursor_visible = true;
    g.cursor_shape = .BLOCK;
    g.cursor_blink = true;
    g.attr = .{};
    g.x = 0;
    g.y = 0;
    g.wrap_pending = false;
    g.autowrap = true;
    g.insert_mode = false;
    set_default_tab_stops(g, 0);
    g.charsets = 0;
    g.top = 0;
    g.bottom = g.rows - 1;
    save_cursor(g);
    g.primary_x = 0;
    g.primary_y = 0;
    g.primary_wrap = false;
    g.primary_charsets = 0;

    for *g.saved it.* = .{};
    for y: 0..g.rows - 1 clear_row(g, y);
}

// The column of the `count`-th tab stop after the cursor, or the last column.
tab_stop_after :: (g: *Grid, count: int) -> int {
    left := count;

    for x: g.x + 1..g.cols - 1 {
        if !g.tab_stops[x] continue;
        left -= 1;
        if left == 0 return x;
    }

    return g.cols - 1;
}

// The column of the `count`-th tab stop before the cursor, or the first column.
tab_stop_before :: (g: *Grid, count: int) -> int {
    left := count;

    for < x: 0..g.x - 1 {
        if !g.tab_stops[x] continue;
        left -= 1;
        if left == 0 return x;
    }

    return 0;
}

// Moves the cells from the cursor on `n` columns to the right; those pushed past the end of the line are lost.
insert_blanks :: (g: *Grid, n: int) {
    base := g.y * g.cols;
    count := min(n, g.cols - g.x);

    for < x: g.x + count..g.cols - 1 g.cells[base + x] = g.cells[base + x - count];
    for x: g.x..g.x + count - 1 g.cells[base + x] = .{ attr = g.attr };

    repair_row(g, g.y);
}

// Relative moves stop at a scroll region's margin unless the cursor is already past it.
up :: (g: *Grid, rows: int) -> int {
    return max(ifx g.y >= g.top then g.top else 0, g.y - rows);
}

down :: (g: *Grid, rows: int) -> int {
    return min(ifx g.y <= g.bottom then g.bottom else g.rows - 1, g.y + rows);
}

// DECSCUSR: 0 and 1 are a blinking block, 2 a steady block, 3 and 4 an underline, 5 and 6 a bar (odd values blink).
set_cursor_style :: (g: *Grid, style: int) {
    if style < 0 || style > 6 return;

    g.cursor_shape = ifx style <= 2 then Cursor_Shape.BLOCK else ifx style <= 4 then Cursor_Shape.UNDERLINE else Cursor_Shape.BAR;
    g.cursor_blink = style == 0 || style % 2 == 1;
}

csi :: (g: *Grid, final: u8, repeated: u32) {
    n := max(1, g.params[0]);

    // Saving the cursor saves a pending wrap with it.
    if final == #char "s" && !g.private_mode {
        save_cursor(g);
        return;
    }

    // REP writes as printing does, so a pending wrap happens. A screenful is as much as can show.
    if final == #char "b" && !g.private_mode {
        if repeated {
            for 1..min(n, g.cells.count) put_code(g, repeated);
        }

        return;
    }

    // Attributes and reports leave the cursor where it is, so a wrap stays pending.
    if final != #char "m" && final != #char "n" && final != #char "c" && !g.private_mode g.wrap_pending = false;

    if g.private_mode {
        if final == #char "h" || final == #char "l" set_private_modes(g, final == #char "h");
        return;
    }

    if final == {
        case #char "A"; g.y = up(g, n);
        case #char "B"; g.y = down(g, n);
        case #char "C"; g.x = min(g.cols - 1, g.x + n);
        case #char "D"; g.x = max(0, g.x - n);
        case #char "E";
            g.y = down(g, n);
            g.x = 0;
        case #char "F";
            g.y = up(g, n);
            g.x = 0;
        case #char "I"; g.x = tab_stop_after(g, n);
        case #char "Z"; g.x = tab_stop_before(g, n);
        case #char "g";
            if g.params[0] == 0 g.tab_stops[g.x] = false;

            if g.params[0] == 3 {
                for *g.tab_stops it.* = false;
            }
        case #char "h"; #through;
        case #char "l";
            for 0..g.param_count - 1 {
                if g.params[it] == 4 g.insert_mode = final == #char "h";
            }
        case #char "G"; g.x = min(g.cols - 1, n - 1);
        case #char "d"; g.y = min(g.rows - 1, n - 1);
        case #char "H"; #through;
        case #char "f";
            g.y = min(g.rows - 1, n - 1);
            g.x = min(g.cols - 1, max(1, g.params[1]) - 1);
        case #char "u"; restore_cursor(g);
        case #char "J";
            if g.params[0] == 3 {
                g.history.count = 0;
                g.history_head = 0;
                return;
            }

            if g.params[0] > 2 return;

            at := g.y * g.cols + g.x;
            start := ifx g.params[0] == 0 then at else 0;
            end := ifx g.params[0] == 1 then at else g.cells.count - 1;

            for i: start..end erase_cell(g, i % g.cols, i / g.cols);

        case #char "K";
            if g.params[0] > 2 return;

            start := ifx g.params[0] == 0 then g.x else 0;
            end := ifx g.params[0] == 1 then g.x else g.cols - 1;

            for x: start..end erase_cell(g, x, g.y);
        case #char "X";
            for x: g.x..min(g.cols - 1, g.x + n - 1) erase_cell(g, x, g.y);
        case #char "@"; insert_blanks(g, n);
        case #char "P";
            n = min(n, g.cols - g.x);
            base := g.y * g.cols;

            for x: g.x..g.cols - n - 1 g.cells[base + x] = g.cells[base + x + n];
            for x: g.cols - n..g.cols - 1 g.cells[base + x] = .{ attr = g.attr };

            repair_row(g, g.y);
        case #char "L"; #through;
        case #char "M";
            if g.y >= g.top && g.y <= g.bottom {
                top := g.top;

                g.top = g.y;
                if final == #char "L" scroll_down(g, n);
                else scroll_up(g, n, false);

                g.top = top;
                g.x = 0;
            }
        case #char "S"; scroll_up(g, n);
        case #char "T"; scroll_down(g, n);
        case #char "r";
            top := n - 1;
            bottom := ifx g.params[1] == 0 then g.rows - 1 else min(g.params[1], g.rows) - 1;

            if top < bottom && bottom < g.rows {
                g.top = top;
                g.bottom = bottom;
                g.x = 0;
                g.y = 0;
            }
        case #char "m"; sgr(g);
        case #char "n";
            if g.params[0] == 5 reply(g, "\x1b[0n");
            if g.params[0] == 6 reply(g, tprint("\x1b[%;%R", g.y + 1, g.x + 1));
        case #char "c"; reply(g, "\x1b[?1;2c");
        case;
    }
}

// DECSET and DECRST (`CSI ? Ps h` and `l`).
set_private_modes :: (g: *Grid, enabled: bool) {
    for i: 0..g.param_count - 1 {
        p := g.params[i];
        if p == 1 g.application_cursor = enabled;
        if p == 7 g.autowrap = enabled;
        if p == 2004 g.bracketed = enabled;
        if p == 25 g.cursor_visible = enabled;
        if p == 12 g.cursor_blink = enabled;

        if p == 1049 && enabled != g.alternate {
            swap(*g.cells, *g.saved);
            g.alternate = enabled;

            if enabled {
                g.primary_x = g.x;
                g.primary_y = g.y;
                g.primary_wrap = g.wrap_pending;
                g.primary_charsets = g.charsets;
                g.wrap_pending = false;
                g.x = 0;
                g.y = 0;
                for y: 0..g.rows - 1 clear_row(g, y);
            } else {
                g.x = min(g.primary_x, g.cols - 1);
                g.y = min(g.primary_y, g.rows - 1);
                g.wrap_pending = g.primary_wrap;
                g.charsets = g.primary_charsets;
            }

            g.top = 0;
            g.bottom = g.rows - 1;
        }
    }
}

repair_row :: (g: *Grid, y: int) {
    for x: 0..g.cols - 1 {
        at := y * g.cols + x;
        c := g.cells[at];
        if c.width == 0 && (x == 0 || g.cells[at - 1].width != 2) g.cells[at] = .{ attr = g.attr };
        if c.width == 2 && (x == g.cols - 1 || g.cells[at + 1].width != 0) g.cells[at] = .{ attr = g.attr };
    }
}

#scope_export

// The colour of entry `index` in the 256 colour palette as 0xRRGGBB: the 16 named colours, the 6x6x6 colour cube, then
// 24 greys. An index outside 0 to 255 is clamped.
//
// ```jai
// #import "Extensions/Terminal";
//
// assert(palette(15) == 0xffffff);
// assert(palette(196) == 0xff0000);
// assert(palette(1000) == palette(255));
// ```
palette :: (index: int) -> u32 {
    basic := u32.[0x161a22, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xd8dee9, 0x4c566a, 0xff6b6b, 0xb5e48c, 0xffdf80, 0x99c1f1, 0xd0a5db, 0xa4e5e0, 0xffffff];
    i := clamp(index, 0, 255);

    if i < 16 return basic[i];

    if i >= 232 {
        v := cast(u32) (8 + (i - 232) * 10);
        return (v << 16) | (v << 8) | v;
    }

    i -= 16;
    r := i / 36;
    b := i % 6;
    green := (i / 6) % 6;

    return (cube(r) << 16) | (cube(green) << 8) | cube(b);
}

#scope_module

cube :: (n: int) -> u32 {
    return cast(u32) (ifx n == 0 then 0 else 55 + n * 40);
}

sgr :: (g: *Grid) {
    i := 0;
    while i < g.param_count {
        p := g.params[i];
        if p == 0 g.attr = .{};
        if p == 1 g.attr.bold = true;
        if p == 3 g.attr.italic = true;
        if p == 4 g.attr.underline = true;
        if p == 7 g.attr.inverse = true;
        if p == 22 g.attr.bold = false;
        if p == 23 g.attr.italic = false;
        if p == 24 g.attr.underline = false;
        if p == 27 g.attr.inverse = false;
        if p >= 30 && p <= 37 g.attr.fg = palette(p - 30);
        if p >= 40 && p <= 47 g.attr.bg = palette(p - 40);
        if p >= 90 && p <= 97 g.attr.fg = palette(p - 90 + 8);
        if p >= 100 && p <= 107 g.attr.bg = palette(p - 100 + 8);
        if p == 39 g.attr.fg = Attr.{}.fg;
        if p == 49 g.attr.bg = Attr.{}.bg;

        if (p == 38 || p == 48) && i + 2 < g.param_count {
            color: u32;
            valid := true;

            if g.params[i + 1] == 5 {
                color = palette(g.params[i + 2]);
                i += 2;
            } else if g.params[i + 1] == 2 && i + 4 < g.param_count {
                color = (cast(u32) clamp(g.params[i + 2], 0, 255) << 16) | (cast(u32) clamp(g.params[i + 3], 0, 255) << 8) | cast(u32) clamp(g.params[i + 4], 0, 255);
                i += 4;
            } else valid = false;

            if valid {
                if p == 38 g.attr.fg = color;
                else g.attr.bg = color;
            }
        }

        i += 1;
    }
}

reply :: (g: *Grid, text: string) {
    // A malicious query stream cannot grow the reply queue without bound.
    if g.replies.count + text.count > 8192 return;
    for text array_add(*g.replies, it);
}
