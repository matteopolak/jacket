// A terminal as a widget: the cells of an `Extensions/Terminal` session painted in the monospace font, with a cursor, a
// selection, scrollback by the wheel, and keys, text and paste going to the shell.

// Options for `terminal_view`.
//
// ```jai
// options := Terminal_Options.{ font_size = 14 };
// assert(options.font_size == 14);
// ```
Terminal_Options :: struct {
    font_size: float; // points; 0 is one over the theme's code size
    focus: bool = true; // take the keyboard focus when built
    on_exit: Handler; // runs once, when the shell has ended and its output is read
}

// Show a terminal session. The widget polls the shell from a timer, follows its own size (the shell is told when it
// changes), draws the cursor as the program asks (block, underline or bar, blinking or steady; a block inverts its
// cell) and as an outline when the terminal has no focus, and handles input while it is focused: typed text, keys, the wheel, a drag to select, and Cmd+C / Cmd+V (Ctrl+Shift+C and
// Ctrl+Shift+V elsewhere) for the clipboard. The session must outlive the widget.
//
// - session: the session to show; start it with `Terminal.start_session`.
// - options: the font size, focus and the handler for the end of the shell.
//
// ```jai,no_run
// Term :: #import "Extensions/Terminal";
//
// session: Term.Session;
// Term.start_session(*session, "/bin/sh");
// defer Term.close_session(*session);
// ui := headless(.{ width = 400, height = 200 });
// defer free(*ui);
// mount(*ui, *session, (s: *Term.Session) {
//     terminal_view(s);
// });
// frame(*ui);
// ```
terminal_view :: (session: *Term.Session, options: Terminal_Options = .{}) -> *Node {
    ui := current_ui();

    view := scoped_new(Terminal_View);
    view.session = session;
    view.options = options;
    view.size = options.font_size;
    view.version = signal(0);
    view.tick = signal(0);
    view.blink = signal(0);

    if view.size <= 0 view.size = theme().mono_size + 1;

    view.pad = theme().padding * 1.25;
    view.cell_h = round_half_up(view.size * 4 / 3);
    view.cell_w = max(1.0, view.size * 0.6);

    node := widget(.LEAF, .CUSTOM, .{ grow = 1, clip = true });

    view.node = node;
    set_label(node, "terminal");
    node.pointer = true;
    node.focusable = true;
    node.paint = paint_terminal;
    node.paint_data = view;
    node.on_input = .{ terminal_input, view };
    node.takes_wheel = true;
    node.line_height = view.cell_h;

    if options.focus focus_node(ui, node);

    on_cleanup(view, (view: *Terminal_View) {
        free(view.composition.data);
    });

    // The shell is polled by a timer that re-arms itself: the effect reads `tick`, so each tick runs it again, which
    // disposes the spent timer and starts the next. A quiet shell is asked less and less often.
    effect(view, (view: *Terminal_View) {
        get(view.tick);
        after(view.poll_seconds, handler(view, (view: *Terminal_View) {
            if poll_terminal(view) view.poll_seconds = POLL_BUSY_SECONDS;
            else view.poll_seconds = min(view.poll_seconds * 2, POLL_QUIET_SECONDS);

            set(view.tick, peek(view.tick) + 1);
        }));
    });

    // A blinking cursor wakes the UI once per blink period, and only when the terminal has focus. Restarting the blink
    // bumps `blink`, which arms the timer again from that moment.
    bind(node, view, terminal_blink);

    return node;
}

// With focus and a blinking cursor, tick once per blink period so the cursor is painted in the right phase. An
// unfocused or steady cursor needs no timer.
terminal_blink :: (view: *Terminal_View, node: *Node) {
    get(view.blink);

    if !interaction_of(node).focused || !view.session.grid.cursor_blink return;

    after(CARET_BLINK_SECONDS, handler(view, (view: *Terminal_View) {
        set(view.blink, peek(view.blink) + 1);
    }));
}

// Show the cursor solid and start its blink over: the user typed or the shell drew.
restart_blink :: (view: *Terminal_View) {
    view.blink_since = view.node.ui.now;
    set(view.blink, peek(view.blink) + 1);
}

// The size in points of one cell of a terminal made by `terminal_view`.
//
// ```jai
// Term :: #import "Extensions/Terminal";
// session: Term.Session;
// session.grid = Term.make_grid(10, 2);
// defer Term.close_session(*session);
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *session, (s: *Term.Session) {
//     terminal_view(s);
// });
// frame(*ui);
// size := terminal_cell_size(find_label(*ui, "terminal"));
// assert(size.x > 0 && size.y > size.x);
// ```
terminal_cell_size :: (node: *Node) -> Vec2 {
    view := cast(*Terminal_View) node.paint_data;

    return .{ view.cell_w, view.cell_h };
}

// A signal that changes whenever the terminal's screen, selection or scroll position does; read it in a binding to show
// something that follows the screen, such as its title.
//
// ```jai
// Term :: #import "Extensions/Terminal";
// session: Term.Session;
// session.grid = Term.make_grid(10, 2);
// defer Term.close_session(*session);
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *session, (s: *Term.Session) {
//     terminal_view(s);
// });
// frame(*ui);
// version := terminal_version(find_label(*ui, "terminal"));
// before := peek(version);
// terminal_changed(find_label(*ui, "terminal"));
// assert(peek(version) == before + 1);
// ```
terminal_version :: (node: *Node) -> *Signal(int) {
    view := cast(*Terminal_View) node.paint_data;

    return view.version;
}

// Repaint a terminal after its session was changed from outside the widget (a test feeding the grid).
//
// ```jai
// Term :: #import "Extensions/Terminal";
// session: Term.Session;
// session.grid = Term.make_grid(10, 2);
// defer Term.close_session(*session);
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *session, (s: *Term.Session) {
//     terminal_view(s);
// });
// frame(*ui);
// Term.feed(*session.grid, "text");
// terminal_changed(find_label(*ui, "terminal"));
// frame(*ui);
// ```
terminal_changed :: (node: *Node) {
    view := cast(*Terminal_View) node.paint_data;

    touch_terminal(view);
}

#scope_module

Terminal_View :: struct {
    session: *Term.Session;
    options: Terminal_Options;
    node: *Node;
    size: float;
    cell_w: float;
    cell_h: float;
    pad: float; // room between the panel's edge and the cells
    version: *Signal(int); // bumped whenever the grid, selection or scroll position changes; the paint reads it
    tick: *Signal(int); // bumped by the polling timer
    blink: *Signal(int); // bumped each blink period as the cursor blinks, and when the blink restarts
    blink_since: float64; // the last time the user typed or the shell drew; the cursor is solid just after
    exited: bool;
    scroll_rest: float; // scrolled rows not yet applied: less than one
    poll_seconds: float = POLL_BUSY_SECONDS; // the wait before the next look at the shell
    press_cell: int = -1; // the cell the left button went down on, until it is released
    press_cols, press_rows: int; // the size of the grid `press_cell` is a cell of
    composition: string; // text an input method is composing, shown at the cursor and not yet sent
}

// The cell index (row * columns + column) under the pointer, clamped to the screen.
cell_under_pointer :: (view: *Terminal_View, ui: *UI_State, node: *Node) -> int {
    grid := *view.session.grid;
    x := clamp(cast(int) ((ui.input.mouse_x - node.rect.x - view.pad) / view.cell_w), 0, grid.cols - 1);
    y := clamp(cast(int) ((ui.input.mouse_y - node.rect.y - view.pad) / view.cell_h), 0, grid.rows - 1);

    return y * grid.cols + x;
}

// The first and last cell of the run of word characters, or of blanks, or of symbols, around `at`.
word_around :: (session: *Term.Session, at: int) -> first: int, last: int {
    cols := session.grid.cols;
    row := at - at % cols;
    kind := cell_kind(Term.visible_cell(session, at).code);
    first := at;
    last := at;

    for 1..at - row {
        i := at - it;
        if cell_kind(Term.visible_cell(session, i).code) != kind break;
        first = i;
    }

    for 1..row + cols - 1 - at {
        i := at + it;
        if cell_kind(Term.visible_cell(session, i).code) != kind break;
        last = i;
    }

    return first, last;
}

cell_kind :: (code: u32) -> int {
    if code == 0 || code == #char " " return 0;
    if code == #char "_" || (code >= #char "0" && code <= #char "9") || (code >= #char "a" && code <= #char "z") || (code >= #char "A" && code <= #char "Z") || code > 127 return 1;

    return 2;
}

// Repaint the terminal. Whatever changed it also restarts the cursor's blink.
touch_terminal :: (view: *Terminal_View) {
    if view.version set(view.version, peek(view.version) + 1);
    if view.node restart_blink(view);
}

// A shell that just spoke or heard from the user is asked again this soon, and a quiet one at most this late.
POLL_BUSY_SECONDS :: 0.016;
POLL_QUIET_SECONDS :: 0.25;

// One poll: drain the shell, follow the widget's size and tell the program when the shell is done. Returns whether the
// shell had anything to say.
poll_terminal :: (view: *Terminal_View) -> bool {
    session := view.session;
    active := Term.pump(session);

    if active touch_terminal(view);

    if !view.exited && Term.finished(session) {
        view.exited = true;

        handler := view.options.on_exit;
        if handler.proc handler.proc(handler.data);
    }

    node := view.node;

    if node.rect.w <= 0 || node.rect.h <= 0 return active;

    cols := max(1, cast(int) ((node.rect.w - 2 * view.pad) / view.cell_w));
    rows := max(1, cast(int) ((node.rect.h - 2 * view.pad) / view.cell_h));

    if (cols != session.grid.cols || rows != session.grid.rows) && Term.resize(session, cols, rows) {
        touch_terminal(view);
        active = true;
    }

    return active;
}

// Send what was typed to the shell and listen for its answer soon: the next poll comes at the busy pace, now.
hurry_terminal :: (view: *Terminal_View) {
    restart_blink(view);
    view.poll_seconds = POLL_BUSY_SECONDS;
    set(view.tick, peek(view.tick) + 1);
}

terminal_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    view := cast(*Terminal_View) data;
    session := view.session;

    if event.kind == {
        case .SCROLL;
            // Points add up across events, so a trackpad's small deltas scroll a row once they reach one.
            view.scroll_rest -= event.dy / view.cell_h;

            rows := cast(int) view.scroll_rest;

            view.scroll_rest -= cast(float) rows;

            if Term.scroll_view(session, rows) touch_terminal(view);
            else if rows != 0 view.scroll_rest = 0; // already at the end of the history
        case .MOUSE_DOWN;
            if event.button != .LEFT return;

            // A plain click selects nothing and clears the old selection; a double click picks the word, a triple click the row.
            at := cell_under_pointer(view, ui, node);

            view.press_cell = Term.shown_cell(session, at);
            view.press_cols = session.grid.cols;
            view.press_rows = session.grid.rows;
            session.selecting = false;
            session.selection_start = -1;
            session.selection_end = -1;

            if ui.click_count >= 3 {
                row := at - at % session.grid.cols;

                session.selection_start = Term.shown_cell(session, row);
                session.selection_end = Term.shown_cell(session, row + session.grid.cols - 1);
            } else if ui.click_count == 2 {
                first, last := word_around(session, at);

                session.selection_start = Term.shown_cell(session, first);
                session.selection_end = Term.shown_cell(session, last);
            }

            touch_terminal(view);
        case .MOUSE_MOVE;
            if !ui.input.mouse_down || view.press_cell < 0 || ui.click_count >= 2 return;

            // A resize during the drag leaves the pressed cell naming another place, or none.
            if view.press_cols != session.grid.cols || view.press_rows != session.grid.rows {
                view.press_cell = -1;
                session.selecting = false;

                return;
            }

            at := Term.shown_cell(session, cell_under_pointer(view, ui, node));

            // The selection begins once the pointer leaves the cell it went down on.
            if !session.selecting {
                if at == view.press_cell return;

                session.selection_start = view.press_cell;
                session.selecting = true;
            }

            session.selection_end = at;
            touch_terminal(view);
        case .MOUSE_UP;
            session.selecting = false;
            view.press_cell = -1;
        case .TEXT;
            buffer: [4] u8;
            n := Utf8.encode(event.character, buffer.data);

            Term.send_input(session, .{ n, buffer.data });
            hurry_terminal(view);
        case .KEY;
            terminal_key(view, ui, event);
        case .COMPOSITION;
            free(view.composition.data);
            view.composition = "";

            if event.commit Term.send_input(session, event.composition);
            else if !event.cancel view.composition = copy_string(event.composition);

            Term.scroll_view(session, -session.view_back); // the marked text is at the cursor of the live screen
            touch_terminal(view);
            hurry_terminal(view);
        case .FOCUS_LOST;
            free(view.composition.data);
            view.composition = "";
            ui.ime_active = false;
            touch_terminal(view);
        case;
            // The terminal takes no commands.
    }
}

terminal_key :: (view: *Terminal_View, ui: *UI_State, event: Input_Event) {
    session := view.session;
    shortcut := command_held(event.mods);

    #if OS != .MACOS shortcut = shortcut && event.mods.shift;

    if shortcut && event.key == cast(Key_Code) #char "C" {
        text := Term.selected_text(session);

        defer free(text.data);
        if ui.hooks.clipboard_set ui.hooks.clipboard_set(text);
    } else if shortcut && event.key == cast(Key_Code) #char "V" {
        if ui.hooks.clipboard_get Term.paste_text(session, ui.hooks.clipboard_get());
    } else {
        // AltGr's character arrives as text.
        ctrl := event.mods.ctrl;

        #if OS != .MACOS ctrl = ctrl && !event.mods.alt;

        Term.send_key(session, event.key, ctrl, shift = event.mods.shift);
    }

    touch_terminal(view); // typing returns to the live screen
    hurry_terminal(view);
}

// The colour a terminal cell draws in. The sixteen ANSI colours come from the theme's `ansi_` roles; other colours
// (256-colour and RGB) are drawn as given. A session cannot tell a default colour from black or white, so black as a
// background and white as text are the panel surface and the text colour, and black as text and white as a
// background (inverse video of the defaults) are `ansi_black` and `ansi_white`.
cell_color :: (rrggbb: u32, background: bool) -> Color {
    for 0..15 {
        if rrggbb == Term.palette(it) return ansi_color(it, background);
    }

    return palette_color(rrggbb);
}

ansi_color :: (index: int, background: bool) -> Color {
    t := theme();

    if index == {
        case 0; return ifx background then t.panel else t.ansi_black;
        case 1; return t.ansi_red;
        case 2; return t.ansi_green;
        case 3; return t.ansi_yellow;
        case 4; return t.ansi_blue;
        case 5; return t.ansi_magenta;
        case 6; return t.ansi_cyan;
        case 7; return ifx background then t.ansi_white else t.text;
        case 8; return t.ansi_bright_black;
        case 9; return t.ansi_bright_red;
        case 10; return t.ansi_bright_green;
        case 11; return t.ansi_bright_yellow;
        case 12; return t.ansi_bright_blue;
        case 13; return t.ansi_bright_magenta;
        case 14; return t.ansi_bright_cyan;
        case; return t.ansi_bright_white;
    }
}

paint_terminal :: (ui: *UI_State, node: *Node) {
    view := cast(*Terminal_View) node.paint_data;
    session := view.session;
    grid := *session.grid;

    get(view.version); // the grid is not a signal; every change to it bumps this one
    get(view.blink);
    view.cell_w = max(1.0, glyph_advance(*ui.text, #char "M", .{ font = .MONO, size = view.size }));
    node.line_height = view.cell_h;

    push_clip(ui, node.rect);
    defer pop_clip(ui);

    origin_x := node.rect.x + view.pad;
    origin_y := node.rect.y + view.pad;

    low := min(session.selection_start, session.selection_end);
    high := max(session.selection_start, session.selection_end);

    cursor := cursor_look(view, ui, node);
    cursor_at := grid.y * grid.cols + grid.x;
    cursor_rect := UI_Rect.{ origin_x + grid.x * view.cell_w, origin_y + grid.y * view.cell_h, view.cell_w, view.cell_h };
    inverted := cursor.drawn && cursor.style == .FILLED_BLOCK;

    // Paint every background first so trailing wide cells cannot cover a glyph's right half.
    for y: 0..grid.rows - 1 {
        for x: 0..grid.cols - 1 {
            at := y * grid.cols + x;
            c := Term.visible_cell(session, at);
            bg := cell_color(ifx c.attr.inverse then c.attr.fg else c.attr.bg, true);

            number := Term.shown_cell(session, at);

            if session.selection_start >= 0 && number >= low && number <= high bg = theme().selection;

            // The default background is the panel's own; only cells that differ from it are painted.
            if inverted && at == cursor_at bg = theme().caret;

            if bg != theme().panel draw_rect(ui, .{ origin_x + x * view.cell_w, origin_y + y * view.cell_h, view.cell_w, view.cell_h }, bg);
        }
    }

    for y: 0..grid.rows - 1 {
        for x: 0..grid.cols - 1 {
            at := y * grid.cols + x;
            c := Term.visible_cell(session, at);
            rect := UI_Rect.{ origin_x + x * view.cell_w, origin_y + y * view.cell_h, view.cell_w, view.cell_h };
            fg := cell_color(ifx c.attr.inverse then c.attr.bg else c.attr.fg, false);

            // The cursor block inverts its cell: the glyph takes the cell's background colour.
            if inverted && at == cursor_at fg = cell_color(ifx c.attr.inverse then c.attr.fg else c.attr.bg, true);

            if c.width == 0 continue;

            buffer: [4] u8;
            n := Utf8.encode(c.code, buffer.data);
            text := string.{ n, buffer.data };
            style := Text_Style.{ font = .MONO, size = view.size, color = fg };

            draw_cell_text(ui, rect.x, rect.y, text, style, c.attr.italic);
            // Synthetic bold shares the same cached glyph and preserves terminal advances.
            if c.attr.bold draw_cell_text(ui, rect.x + 0.6, rect.y, text, style, c.attr.italic);
            if c.attr.underline draw_rect(ui, .{ rect.x, rect.y + view.cell_h - 3, view.cell_w * c.width, 1 }, fg);
        }
    }

    // Say where the cursor is, for the input method's candidates, and draw what it is composing there.
    if interaction_of(node).focused {
        ui.ime_active = true;
        ui.ime_rect = cursor_rect;

        if view.composition.count {
            style := Text_Style.{ font = .MONO, size = view.size, color = theme().text };
            width := text_width(*ui.text, view.composition, style);

            draw_rect(ui, .{ cursor_rect.x, cursor_rect.y, width, view.cell_h }, theme().panel);
            draw_text(ui, cursor_rect.x, cursor_rect.y, view.composition, style);
            draw_rect(ui, .{ cursor_rect.x, cursor_rect.y + view.cell_h - 2, width, 1 }, theme().accent);

            return;
        }
    }

    if cursor.drawn {
        caret := theme().caret;
        line := max(1.0, 1 / ui.text.scale);

        if #complete cursor.style == {
            case .FILLED_BLOCK; // drawn with the cell
            case .HOLLOW_BLOCK; draw_rect(ui, cursor_rect, .{}, 0, max(line, 1), caret);
            case .UNDERLINE; draw_rect(ui, .{ cursor_rect.x, cursor_rect.y + cursor_rect.h - 2, cursor_rect.w, 2 }, caret);
            case .BAR; draw_rect(ui, .{ cursor_rect.x, cursor_rect.y, 2, cursor_rect.h }, caret);
        }
    }
}

// How the cursor is drawn.
Cursor_Style :: enum u8 {
    FILLED_BLOCK; // inverts its cell
    HOLLOW_BLOCK; // an outline, for a terminal without focus
    UNDERLINE;
    BAR;
}

Cursor_Look :: struct {
    drawn: bool; // false while hidden by the program, scrolled back, or in the off phase of a blink
    style: Cursor_Style;
}

// What to draw for the cursor now. A terminal with focus draws the shape the program asked for, blinking if it asked for
// that and with each key press or output starting the cycle solid; one without focus draws a still outline of a block.
cursor_look :: (view: *Terminal_View, ui: *UI_State, node: *Node) -> Cursor_Look {
    grid := *view.session.grid;

    if !grid.cursor_visible || view.session.view_back != 0 return .{};

    if !interaction_of(node).focused || ui.window_blurred return .{ true, .HOLLOW_BLOCK };

    if grid.cursor_blink && !blink_shown(ui.now, view.blink_since) return .{};

    shape := ifx grid.cursor_shape == .UNDERLINE then Cursor_Style.UNDERLINE else ifx grid.cursor_shape == .BAR then Cursor_Style.BAR else Cursor_Style.FILLED_BLOCK;

    return .{ true, shape };
}

// Shear cached glyphs by emitting horizontal strips; no extra font faces or atlas entries.
draw_cell_text :: (ui: *UI_State, x: float, y: float, text: string, style: Text_Style, italic: bool) {
    sink := sink_of(ui);
    start := sink.count;

    draw_text(ui, x, y, text, style);
    if !italic || sink.count == start return;

    glyph := sink.*[sink.count - 1];

    sink.count -= 1;
    rows := max(1, cast(int) (glyph.rect.h * ui.text.scale));

    for row: 0..rows - 1 {
        strip := glyph;
        fraction := cast(float) row / rows;
        next := cast(float) (row + 1) / rows;

        strip.rect.y = glyph.rect.y + fraction * glyph.rect.h;
        strip.rect.h = glyph.rect.h / rows;
        strip.rect.x += (1 - fraction) * glyph.rect.h * 0.2;
        strip.uv.y = glyph.uv.y + fraction * (glyph.uv.w - glyph.uv.y);
        strip.uv.w = glyph.uv.y + next * (glyph.uv.w - glyph.uv.y);
        array_add(sink, strip);
    }
}
