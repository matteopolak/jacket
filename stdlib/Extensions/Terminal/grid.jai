#scope_module

#scope_export

// A blank screen of `cols` by `rows` cells with the cursor at the top left. Both must be positive.
//
// ```jai
// #import "Extensions/Terminal";
//
// g := make_grid(80, 24);
// defer free_grid(*g);
// assert(g.cols == 80 && g.rows == 24);
// ```
make_grid :: (cols: int, rows: int) -> Grid {
    assert(cols > 0 && rows > 0);
    g := Grid.{ cols = cols, rows = rows, bottom = rows - 1 };
    g.parser.options.max_param_value = 1000000;
    g.cells = NewArray(cols * rows, Cell);
    g.saved = NewArray(cols * rows, Cell);
    g.tab_stops = NewArray(cols, bool);
    set_default_tab_stops(*g, 0);

    return g;
}

#scope_module

#scope_export

// Releases the cells, scrollback, queued replies and title of `g` and leaves it empty.
//
// ```jai
// #import "Extensions/Terminal";
//
// g := make_grid(4, 2);
// free_grid(*g);
// assert(g.cells.count == 0);
// ```
free_grid :: (g: *Grid) {
    array_free(g.cells);
    array_free(g.saved);
    array_free(g.tab_stops);
    array_free(g.history);
    array_free(g.replies);
    free(g.title);
    g.* = .{};
}

#scope_module

// A tab stop every eight columns, from column `first` on.
set_default_tab_stops :: (g: *Grid, first: int) {
    for x: first..g.tab_stops.count - 1 g.tab_stops[x] = x % 8 == 0;
}

// What erasing leaves behind: a space in the current colours, with no text style.
blank_cell :: (g: *Grid) -> Cell {
    return .{ attr = .{ fg = g.attr.fg, bg = g.attr.bg } };
}

clear_row :: (g: *Grid, row: int) {
    for x: 0..g.cols - 1 g.cells[row * g.cols + x] = blank_cell(g);
}

scroll_up :: (g: *Grid, count: int = 1, record_history: bool = true) {
    for 1..min(count, g.bottom - g.top + 1) {
        if record_history && g.top == 0 && g.bottom == g.rows - 1 && !g.alternate record_row(g, g.cells.data);

        for y: g.top..g.bottom - 1 {
            for x: 0..g.cols - 1 g.cells[y * g.cols + x] = g.cells[(y + 1) * g.cols + x];
        }

        clear_row(g, g.bottom);
    }
}

// Appends the `cols` cells at `row` to the scrollback, over the oldest row once it is full.
record_row :: (g: *Grid, row: *Cell) {
    if g.history_limit <= 0 return;

    g.scrolled += 1;

    // A limit changed since the ring filled leaves it to be laid out again.
    capacity := g.history_limit * g.cols;
    if g.history.count > capacity || (g.history_head != 0 && g.history.count < capacity) straighten_history(g, capacity);

    if g.history.count < capacity {
        for x: 0..g.cols - 1 array_add(*g.history, row[x]);
    } else {
        // Recycle the oldest row instead of copying the entire scrollback on each LF.
        for x: 0..g.cols - 1 g.history[g.history_head + x] = row[x];
        g.history_head = (g.history_head + g.cols) % g.history.count;
    }
}

// Puts the scrollback in order from its oldest row, keeping the newest `capacity` cells at most.
straighten_history :: (g: *Grid, capacity: int) {
    kept := min(g.history.count, capacity);
    cells := NewArray(kept, Cell, initialize = false);

    defer array_free(cells);
    for *cells it.* = history_cell(g, g.history.count - kept + it_index);

    g.history.count = 0;
    g.history_head = 0;
    for cells array_add(*g.history, it);
}

scroll_down :: (g: *Grid, count: int = 1) {
    for 1..min(count, g.bottom - g.top + 1) {
        for < y: g.top + 1..g.bottom {
            for x: 0..g.cols - 1 g.cells[y * g.cols + x] = g.cells[(y - 1) * g.cols + x];
        }

        clear_row(g, g.top);
    }
}

linefeed :: (g: *Grid) {
    g.wrap_pending = false;
    if g.y == g.bottom scroll_up(g);
    else g.y = min(g.rows - 1, g.y + 1);
}

// Erase both halves when overwriting a wide glyph.
erase_cell :: (g: *Grid, x: int, y: int) {
    at := y * g.cols + x;
    old := g.cells[at];

    if old.width == 0 && x > 0 g.cells[at - 1] = blank_cell(g);
    if old.width == 2 && x + 1 < g.cols g.cells[at + 1] = blank_cell(g);

    g.cells[at] = blank_cell(g);
}

// Columns a code point takes (0, 1 or 2) from the Unicode tables; a zero-width mark has no cell of
// its own and is dropped.
cell_width :: (code: u32) -> int {
    return Text.code_point_width(code);
}

put_code :: (g: *Grid, code: u32) {
    width := min(cell_width(code), g.cols);
    if width == 0 return;

    if g.wrap_pending || g.x + width > g.cols {
        if g.autowrap {
            g.x = 0;
            linefeed(g);
        } else {
            g.x = g.cols - width;
        }
    }

    if g.insert_mode insert_blanks(g, width);

    erase_cell(g, g.x, g.y);
    if width == 2 erase_cell(g, g.x + 1, g.y);

    g.cells[g.y * g.cols + g.x] = .{ code = code, width = width, attr = g.attr };
    if width == 2 g.cells[g.y * g.cols + g.x + 1] = .{ code = 0, width = 0, attr = g.attr };

    g.last_graphic = code;
    g.x += width;
    if g.x >= g.cols {
        g.x = g.cols - 1;
        g.wrap_pending = g.autowrap;
    }
}

#scope_export

// Changes the screen to `cols` by `rows`, keeping the cells that still fit. When there are too few rows for the
// cursor, the screen's top rows leave until its row fits: those of the primary screen go to the scrollback. A
// change of width drops the scrollback (lines are not reflowed), and a wide character cut by the new right edge
// becomes blank. Both must be positive.
//
// ```jai
// #import "Extensions/Terminal";
//
// g := make_grid(4, 3);
// defer free_grid(*g);
// feed(*g, "a\r\nb\r\nc");
// resize_grid(*g, 4, 2);
// assert(g.y == 1 && history_cell(*g, 0).code == 97); // "a" scrolled off the top
// resize_grid(*g, 8, 3);
// assert(g.cols == 8 && g.rows == 3);
// ```
resize_grid :: (g: *Grid, cols: int, rows: int) {
    assert(cols > 0 && rows > 0);
    if cols == g.cols && rows == g.rows return;

    cells := NewArray(cols * rows, Cell);
    saved := NewArray(cols * rows, Cell);

    // How many rows leave the top of each buffer. Under the alternate screen the primary one is in `saved`.
    shift := max(0, g.y - rows + 1);
    saved_shift := ifx g.alternate then max(0, g.primary_y - rows + 1) else 0;

    if g.alternate {
        for y: 0..saved_shift - 1 record_row(g, g.saved.data + y * g.cols);
    } else {
        for y: 0..shift - 1 record_row(g, g.cells.data + y * g.cols);
    }

    copy_rows(cells, cols, rows, g.cells, g.cols, g.rows, shift);
    copy_rows(saved, cols, rows, g.saved, g.cols, g.rows, saved_shift);

    array_free(g.cells);
    array_free(g.saved);

    if cols != g.cols {
        array_free(g.history); // old history rows have the old width; no reflow yet
        g.history = type_of(g.history).{};
        g.history_head = 0;
    }

    tab_stops := NewArray(cols, bool);
    kept := min(cols, g.tab_stops.count);

    memcpy(tab_stops.data, g.tab_stops.data, kept * size_of(bool));

    array_free(g.tab_stops);

    g.tab_stops = tab_stops;
    set_default_tab_stops(g, kept);

    g.cells = cells;
    g.saved = saved;
    g.cols = cols;
    g.rows = rows;
    g.x = min(g.x, cols - 1);
    g.y = min(g.y - shift, rows - 1);
    g.save_y = max(0, g.save_y - shift);
    g.primary_y = max(0, g.primary_y - saved_shift);
    g.top = 0;
    g.bottom = rows - 1;
    g.wrap_pending = false;
    g.save_wrap = false;
    g.primary_wrap = false;
}

#scope_module

// Copies what fits of `from` (`from_cols` by `from_rows`), starting at its row `first`, to the top left of `to`.
copy_rows :: (to: [] Cell, cols: int, rows: int, from: [] Cell, from_cols: int, from_rows: int, first: int) {
    for y: 0..min(rows, from_rows - first) - 1 {
        for x: 0..min(cols, from_cols) - 1 to[y * cols + x] = from[(y + first) * from_cols + x];

        // A wide cell clipped by the new edge becomes blank.
        if to[y * cols + cols - 1].width == 2 to[y * cols + cols - 1] = .{};
    }
}

#scope_export

// The text of one screen row, one character per cell (the trailing half of a wide character adds none). The caller
// frees it.
//
// ```jai
// #import "Extensions/Terminal";
//
// g := make_grid(4, 1);
// defer free_grid(*g);
// feed(*g, "ab");
// text := row_text(*g, 0);
// defer free(text);
// assert(text == "ab  ");
// ```
row_text :: (g: *Grid, row: int) -> string {
    b: String_Builder;

    for x: 0..g.cols - 1 {
        c := g.cells[row * g.cols + x];
        if c.width == 0 continue;

        buf: [4] u8;
        text := string.{ 4, buf.data };

        U.character_utf32_to_utf8(c.code, *text);
        append(*b, text);
    }

    return builder_to_string(*b);
}

#scope_module

#scope_export

// A logical cell in scrollback, oldest first; storage is a row-aligned ring.
history_cell :: (g: *Grid, index: int) -> Cell {
    return g.history[(g.history_head + index) % g.history.count];
}

#scope_module
