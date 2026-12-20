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
    array_free(g.history);
    array_free(g.replies);
    free(g.title);
    g.* = .{};
}

#scope_module

clear_row :: (g: *Grid, row: int) {
    for x: 0..g.cols - 1 g.cells[row * g.cols + x] = .{ attr = g.attr };
}

scroll_up :: (g: *Grid, count: int = 1, record_history: bool = true) {
    for 1..min(count, g.bottom - g.top + 1) {
        if record_history && g.top == 0 && g.bottom == g.rows - 1 && !g.alternate && g.history_limit > 0 {
            if g.history.count < g.history_limit * g.cols {
                for x: 0..g.cols - 1 array_add(*g.history, g.cells[x]);
            } else {
                // Recycle the oldest row instead of copying the entire scrollback on each LF.
                for x: 0..g.cols - 1 g.history[g.history_head + x] = g.cells[x];
                g.history_head = (g.history_head + g.cols) % g.history.count;
            }
        }

        for y: g.top..g.bottom - 1 {
            for x: 0..g.cols - 1 g.cells[y * g.cols + x] = g.cells[(y + 1) * g.cols + x];
        }

        clear_row(g, g.bottom);
    }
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

    if old.width == 0 && x > 0 g.cells[at - 1] = .{ attr = g.attr };
    if old.width == 2 && x + 1 < g.cols g.cells[at + 1] = .{ attr = g.attr };

    g.cells[at] = .{ attr = g.attr };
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
        g.x = 0;
        linefeed(g);
    }

    erase_cell(g, g.x, g.y);
    if width == 2 erase_cell(g, g.x + 1, g.y);

    g.cells[g.y * g.cols + g.x] = .{ code = code, width = width, attr = g.attr };
    if width == 2 g.cells[g.y * g.cols + g.x + 1] = .{ code = 0, width = 0, attr = g.attr };

    g.x += width;
    if g.x >= g.cols {
        g.x = g.cols - 1;
        g.wrap_pending = true;
    }
}

#scope_export

// Changes the screen to `cols` by `rows`, keeping the cells that still fit. A wide character cut by the new right
// edge becomes blank.
//
// ```jai
// #import "Extensions/Terminal";
//
// g := make_grid(4, 2);
// defer free_grid(*g);
// resize_grid(*g, 8, 3);
// assert(g.cols == 8 && g.rows == 3);
// ```
resize_grid :: (g: *Grid, cols: int, rows: int) {
    if cols == g.cols && rows == g.rows return;

    cells := NewArray(cols * rows, Cell);
    saved := NewArray(cols * rows, Cell);

    for y: 0..min(rows, g.rows) - 1 {
        for x: 0..min(cols, g.cols) - 1 {
            cells[y * cols + x] = g.cells[y * g.cols + x];
            saved[y * cols + x] = g.saved[y * g.cols + x];
        }

        // A wide cell clipped by the new edge becomes blank.
        if cells[y * cols + cols - 1].width == 2 cells[y * cols + cols - 1] = .{};
        if saved[y * cols + cols - 1].width == 2 saved[y * cols + cols - 1] = .{};
    }

    array_free(g.cells);
    array_free(g.saved);
    array_free(g.history); // old history rows have the old width; no reflow yet
    g.history = type_of(g.history).{};
    g.history_head = 0;
    g.cells = cells;
    g.saved = saved;
    g.cols = cols;
    g.rows = rows;
    g.x = min(g.x, cols - 1);
    g.y = min(g.y, rows - 1);
    g.top = 0;
    g.bottom = rows - 1;
    g.wrap_pending = false;
}

#scope_module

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
