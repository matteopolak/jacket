// A terminal emulator without a window: a screen grid that a streaming VT parser fills, scrollback, and a `Session`
// that runs a shell on a pseudoterminal, feeds its output to the grid and encodes keys back to it. A view (such as
// `terminal_view` in Extensions/UI) paints the grid. A program that wants the terminal's bytes itself runs a `Child` with
// `open_child`, `read_child` and `write_child`.
//
// ```jai,only(linux, macos)
// #import "String";
// Terminal :: #import "Extensions/Terminal";
//
// session: Terminal.Session;
// assert(Terminal.start_session(*session, "/bin/sh", "printf hi", 20, 4));
// defer Terminal.close_session(*session);
//
// for 0..999 {
//     Terminal.pump(*session);
//     if session.eof && session.child.exited break;
//     sleep_milliseconds(2);
// }
//
// text := Terminal.row_text(*session.grid, 0);
// defer free(text);
// assert(begins_with(text, "hi"));
// ```

// test: skip_on(.WASM, reason = "a terminal needs a pseudoterminal, which wasm does not have")

#scope_module

#import "Basic";
U :: #import "Unicode";
Text :: #import "Extensions/Unicode";
Vt :: #import "Extensions/Vt";
#import "Input";

#load "grid.jai";
#load "parser.jai";
#load "child.jai";
#load "session.jai";

#scope_export

// How a cell is drawn: its colours as 0xRRGGBB and the text styles the escape sequences switch on.
Attr :: struct {
    fg: u32 = 0xd8dee9;
    bg: u32 = 0x161a22;
    bold: bool;
    italic: bool;
    underline: bool;
    inverse: bool;
}

// One character position on the screen.
Cell :: struct {
    code: u32 = 32;
    width: int = 1; // 0 is the trailing half of a wide glyph
    attr: Attr;
}

// The shape programs ask for with `CSI Ps SP q`; a new grid has a block. `Grid.cursor_blink` says whether it blinks.
//
// ```jai
// g := make_grid(8, 2);
// defer free_grid(*g);
// feed(*g, "\x1b[5 q");
// assert(g.cursor_shape == .BAR && g.cursor_blink);
// ```
Cursor_Shape :: enum u8 {
    BLOCK;
    UNDERLINE;
    BAR;
}

// The screen a parser fills: `rows` lines of `cols` cells, the cursor, the scrollback and the modes the program has
// set. Make one with [make_grid] and release it with [free_grid].
Grid :: struct {
    cols: int;
    rows: int;
    cells: [] Cell;
    saved: [] Cell;
    history: [..] Cell;
    history_limit: int = 2000;
    history_head: int;
    scrolled: int; // rows that have left the screen for the history, ever
    x: int;
    y: int;
    save_x: int;
    save_y: int;
    save_wrap: bool; // `wrap_pending` as saved with the cursor
    save_attr: Attr;
    primary_x: int;
    primary_y: int;
    primary_wrap: bool;
    top: int;
    bottom: int;
    attr: Attr;
    alternate: bool;
    bracketed: bool;
    application_cursor: bool;
    replies: [..] u8;
    cursor_visible: bool = true;
    cursor_shape: Cursor_Shape;
    cursor_blink: bool = true;
    wrap_pending: bool;
    autowrap: bool = true; // whether a character past the last column goes to the next line
    insert_mode: bool; // whether a character moves the rest of its line right
    tab_stops: [] bool; // one for each column
    charsets: u8; // `G0_LINES`, `G1_LINES` and `SHIFTED_OUT`
    save_charsets: u8;
    primary_charsets: u8;
    last_graphic: u32; // what `CSI b` repeats, 0 after a control
    parser: Vt.Vt_Parser;
    params: [32] int;
    param_count: int = 1;
    private_mode: bool;
    title: string;
}
