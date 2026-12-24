// A shell on a pseudoterminal and the screen it draws: input goes to the child, output goes through the parser to the grid.
#scope_export

// One terminal: the screen grid, the child on its pseudoterminal, input waiting to be sent, and what a view needs to
// remember (the selection and how far it is scrolled back). A session with no child (`start_session` not called) is a
// bare screen that `feed` fills, which is what tests use. Close it with `close_session`; do not copy a live one.
//
// ```jai
// #import "String";
// session: Session;
// session.grid = make_grid(10, 2);
// defer close_session(*session);
// feed(*session.grid, "hi");
// text := row_text(*session.grid, 0);
// defer free(text);
// assert(begins_with(text, "hi"));
// ```
Session :: struct {
    grid: Grid;
    child: Child;
    pending: [..] u8; // input not yet written to the child
    sent: int;
    // The first and last selected cells, -1 for none. Cells are counted from the first row the session had, so a
    // selection stays on its text as output scrolls; `shown_cell` gives the number of a cell on screen.
    selection_start: int = -1;
    selection_end: int = -1;
    selecting: bool;
    view_back: int; // rows scrolled back into the history
    eof: bool; // the child's output ended
}

// Start `shell` on a pseudoterminal of `cols` by `rows` cells (`command` is run with `-c` when it is not empty), in
// `directory` when one is given. Returns false when the pseudoterminal or the child could not be made.
//
// ```jai,no_run
// session: Session;
// if start_session(*session, "/bin/sh", "", 80, 24) close_session(*session);
// ```
start_session :: (session: *Session, shell: string, command := "", cols := 80, rows := 24, directory := "") -> bool {
    child, ok := open_child(shell, command, cols, rows, directory);

    if !ok return false;

    session.* = .{};
    session.child = child;
    session.grid = make_grid(cols, rows);

    return true;
}

// Close the child and free the screen.
close_session :: (session: *Session) {
    close_child(*session.child);
    free_grid(*session.grid);
    array_free(session.pending);
    session.pending = type_of(session.pending).{};
    session.sent = 0;
}

// Queue `text` for the child. Typing returns the view to the live screen.
send_input :: (session: *Session, text: string) {
    queue_input(session, text);
    session.view_back = 0;
}

// Queue pasted text, in the bracketed-paste markers when the child asked for them. Control characters other than
// tab and line breaks are left out (C0, Delete and C1), so pasted text cannot end the markers, start an escape
// sequence or signal the program.
//
// ```jai
// session: Session;
// session.grid = make_grid(10, 2);
// defer close_session(*session);
// paste_text(*session, "ls\x1b[201~\x03");
// assert(string.{ session.pending.count, session.pending.data } == "ls[201~");
// ```
paste_text :: (session: *Session, text: string) {
    if session.grid.bracketed send_input(session, "\x1b[200~");

    i := 0;
    start := 0;

    while i < text.count {
        byte := text[i];
        size := 0;

        if (byte < 32 && byte != #char "\t" && byte != #char "\n" && byte != #char "\r") || byte == 127 size = 1;
        else if byte == 0xC2 && i + 1 < text.count && text[i + 1] >= 0x80 && text[i + 1] < 0xA0 size = 2; // C1 in UTF-8

        if size {
            send_input(session, .{ i - start, text.data + start });
            i += size;
            start = i;
        } else {
            i += 1;
        }
    }

    send_input(session, .{ text.count - start, text.data + start });

    if session.grid.bracketed send_input(session, "\x1b[201~");
}

// Write queued input to the child and read its output into the grid, a bounded amount each call so a noisy child cannot
// starve the program. Returns whether the grid or the view changed.
pump :: (session: *Session) -> changed: bool {
    if !child_is_open(*session.child) return false;

    changed := false;
    view := session.view_back;

    if session.sent < session.pending.count {
        text := string.{ session.pending.count - session.sent, session.pending.data + session.sent };
        session.sent += write_child(*session.child, text);
    }

    if session.sent == session.pending.count {
        session.pending.count = 0;
        session.sent = 0;
    }

    buffer: [8192] u8;

    for 0..15 {
        n := read_child(*session.child, buffer);

        if n < 0 {
            session.eof = true;
            break;
        }

        if n == 0 break;

        scrolled := session.grid.scrolled;

        feed(*session.grid, .{ n, buffer.data });

        // A view scrolled back stays on its text as rows enter the history under it.
        if session.view_back session.view_back += session.grid.scrolled - scrolled;

        changed = true;
    }

    // Replies wait in the grid's bounded queue until the child has taken what was sent before, so one
    // that asks and never reads cannot grow `pending` without bound.
    if session.grid.replies.count && !session.pending.count {
        queue_input(session, .{ session.grid.replies.count, session.grid.replies.data });
        session.grid.replies.count = 0;
        changed = true;
    }

    if session.grid.alternate session.view_back = 0;
    else session.view_back = min(session.view_back, session.grid.history.count / session.grid.cols);

    poll_exit(*session.child);

    return changed || session.view_back != view;
}

// Whether the child has ended and everything it wrote has been read.
finished :: (session: *Session) -> bool {
    return session.eof && session.child.exited;
}

// Give the screen and the child's terminal another size. Returns false, changing nothing, for a size below one cell
// or when the child refused it.
//
// ```jai
// session: Session;
// session.grid = make_grid(10, 2);
// defer close_session(*session);
// assert(resize(*session, 20, 4));
// assert(!resize(*session, 0, 4) && session.grid.cols == 20);
// ```
resize :: (session: *Session, cols: int, rows: int) -> bool {
    if cols < 1 || rows < 1 return false;
    if cols == session.grid.cols && rows == session.grid.rows return true;

    if child_is_open(*session.child) && !resize_child(*session.child, cols, rows) return false;

    resize_grid(*session.grid, cols, rows);
    session.selection_start = -1;
    session.selection_end = -1;
    session.view_back = 0;

    return true;
}

// Scroll the view back (positive `rows`) or forward through the history. Returns whether it moved.
scroll_view :: (session: *Session, rows: int) -> bool {
    old := session.view_back;
    limit := ifx session.grid.alternate then 0 else session.grid.history.count / session.grid.cols;

    session.view_back = clamp(session.view_back + rows, 0, limit);

    return session.view_back != old;
}

// Send a key to the child as a terminal would: control letters (with `ctrl` held), Enter, Backspace, Tab, Escape, arrows, Home and End
// (application cursor mode when the child asked for it), Insert, Delete, Page Up, Page Down, F1 to F12 and, with
// `shift` held, Shift+Tab. Returns whether the key
// meant something to a terminal.
send_key :: (session: *Session, key: Key_Code, ctrl := false, shift := false) -> bool {
    if ctrl && cast(int) key >= 64 && cast(int) key <= 95 {
        byte := cast(u8) (cast(int) key & 31);
        send_input(session, .{ 1, *byte });
        return true;
    }

    text := special_key(key);

    if shift && key == .TAB text = "\x1b[Z";

    if !text.count return false;

    if session.grid.application_cursor && text.count == 3 && text[1] == #char "[" && text[2] != #char "Z" {
        // Arrow keys and Home/End use SS3 in application cursor mode.
        bytes: [3] u8;

        memcpy(bytes.data, text.data, 3);
        bytes[1] = #char "O";
        send_input(session, .{ 3, bytes.data });
    } else {
        send_input(session, text);
    }

    return true;
}

// The cell shown at `at` (row * columns + column) of the visible screen, which scrolled back is partly history.
visible_cell :: (session: *Session, at: int) -> Cell {
    g := *session.grid;
    // The scrollback may have been cleared since the view moved.
    back := min(session.view_back, g.history.count / g.cols);
    index := g.history.count - back * g.cols + at;

    if index < g.history.count return history_cell(g, index);

    return g.cells[index - g.history.count];
}

// The number `selection_start` and `selection_end` use for the cell shown at `at` (row * columns + column).
//
// ```jai
// session: Session;
// session.grid = make_grid(4, 2);
// defer close_session(*session);
// feed(*session.grid, "a\r\nb\r\nc");
// assert(shown_cell(*session, 0) == 4); // the first row has scrolled away
// ```
shown_cell :: (session: *Session, at: int) -> int {
    return (session.grid.scrolled - session.view_back) * session.grid.cols + at;
}

// The selected text, one line per row without its trailing blanks, in an allocation the caller frees; empty when
// nothing is selected. Rows that have left the history are left out.
selected_text :: (session: *Session) -> string {
    b: String_Builder;

    if session.selection_start < 0 return builder_to_string(*b);

    low := min(session.selection_start, session.selection_end);
    high := max(session.selection_start, session.selection_end);

    g := *session.grid;
    screen := g.scrolled * g.cols;
    blanks := 0; // held back until the row goes on

    for i: low..high {
        // Below 0 the cell is in the history.
        at := i - screen;

        if at < -g.history.count || at >= g.cells.count continue;

        c: Cell;

        if at < 0 c = history_cell(g, g.history.count + at);
        else c = g.cells[at];

        if c.width != 0 {
            if c.code == 0 || c.code == #char " " {
                blanks += 1;
            } else {
                for 1..blanks append(*b, " ");

                blanks = 0;

                buffer: [4] u8;
                text := string.{ 4, buffer.data };

                U.character_utf32_to_utf8(c.code, *text);
                append(*b, text);
            }
        }

        if i % g.cols == g.cols - 1 {
            blanks = 0;
            if i != high append(*b, "\n");
        }
    }

    // A selection that ends inside a row keeps the blanks it covers.
    for 1..blanks append(*b, " ");

    return builder_to_string(*b);
}

#scope_module

queue_input :: (session: *Session, text: string) {
    for text array_add(*session.pending, it);
}

special_key :: (key: Key_Code) -> string {
    if key == {
        case .ENTER; return "\r";
        case .BACKSPACE; return "\x7f";
        case .TAB; return "\t";
        case .ESCAPE; return "\x1b";
        case .ARROW_UP; return "\x1b[A";
        case .ARROW_DOWN; return "\x1b[B";
        case .ARROW_RIGHT; return "\x1b[C";
        case .ARROW_LEFT; return "\x1b[D";
        case .HOME; return "\x1b[H";
        case .END; return "\x1b[F";
        case .DELETE; return "\x1b[3~";
        case .INSERT; return "\x1b[2~";
        case .PAGE_UP; return "\x1b[5~";
        case .PAGE_DOWN; return "\x1b[6~";
        case .F1; return "\x1bOP";
        case .F2; return "\x1bOQ";
        case .F3; return "\x1bOR";
        case .F4; return "\x1bOS";
        case .F5; return "\x1b[15~";
        case .F6; return "\x1b[17~";
        case .F7; return "\x1b[18~";
        case .F8; return "\x1b[19~";
        case .F9; return "\x1b[20~";
        case .F10; return "\x1b[21~";
        case .F11; return "\x1b[23~";
        case .F12; return "\x1b[24~";
        case; return "";
    }
}
