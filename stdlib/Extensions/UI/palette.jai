// The command palette: a text field over a list of commands that narrows as you type. Arrow keys move the highlight, Enter
// runs it, Escape or a click outside closes it. A program lists its commands, opens the palette from a shortcut and
// leaves the rest to it.

// One line of a command palette.
//
// ```jai
// command := Palette_Command.{ label = "Save", shortcut = "Ctrl+S", icon = .SAVE };
// assert(command.label == "Save");
// ```
Palette_Command :: struct {
    label: string;
    shortcut: string; // shown right-aligned and muted; it is only text, the app handles the keys
    icon: Icon;
    on_run: Handler; // runs after the palette closes
    on_preview: Handler; // runs when the keys or typing highlight the command, before it is chosen; undo it in `Palette_Options.on_close`
}

// Options for `command_palette`.
//
// ```jai
// options := Palette_Options.{ placeholder = "Go to file" };
// assert(options.lines == 10);
// ```
Palette_Options :: struct {
    placeholder: string = "Type a command";
    lines: int = 10; // how many matches show at once
    width: float = 480;
    top: float = 48; // the distance from the top of the window
    selected: int; // the line highlighted when it opens; opening does not preview it
    on_close: Handler; // runs once when the palette closes, whether or not a command ran; it runs before the chosen command's `on_run`
}

// Whether the letters of `query` appear in `text` in order, ignoring case and spaces: "sv as" finds "Save As".
//
// ```jai
// assert(palette_match("Save As", "svas"));
// assert(palette_match("Save As", "SAVE a"));
// assert(!palette_match("Save As", "sa vv"));
// assert(palette_match("anything", ""));
// ```
palette_match :: (text: string, query: string) -> bool {
    at := 0;

    for query {
        if it == #char " " continue;

        found := false;

        while at < text.count {
            c := text[at];

            at += 1;

            if lower_ascii(c) == lower_ascii(it) {
                found = true;
                break;
            }
        }

        if !found return false;
    }

    return true;
}

// Which bytes of `text` the letters of `query` match: the next letter of the query, skipping spaces, is matched by the next
// letter of the text that equals it, ignoring case. These are the letters a palette draws in the accent colour. The array is in
// temporary storage.
//
// ```jai
// matched := palette_matches("Save As", "sa s");
// assert(matched.count == 7 && matched[0] && matched[1] && !matched[2] && !matched[3] && matched[6]);
// ```
palette_matches :: (text: string, query: string) -> [] bool {
    matched := NewArray(text.count, bool,, temp);
    at := 0;

    for text {
        while at < query.count && query[at] == #char " " at += 1;

        if at < query.count && lower_ascii(it) == lower_ascii(query[at]) {
            matched[it_index] = true;
            at += 1;
        }
    }

    return matched;
}

// Open a command palette over the window, with its field focused.
//
// - ui: the UI to open it in.
// - commands: the choices, in the order they list. The labels and shortcuts are copied; the handlers' data must outlive
//   the palette.
// - options: the prompt, the number of lines shown at once and the close handler. Every match is in the list, which scrolls; Up,
//   Down, Page Up and Page Down move the highlight and keep it in view.
//
// ```jai
// ui := headless(.{ width = 800, height = 600 });
// defer free(*ui);
// frame(*ui);
// ran := 0;
// commands: [2] Palette_Command = .[
//     .{ label = "Open File", on_run = handler(*ran, (n: *int) {
//         n.* += 1;
//     }) },
//     .{ label = "Save File", on_run = handler(*ran, (n: *int) {
//         n.* += 10;
//     }) },
// ];
// palette := command_palette(*ui, commands);
// frame(*ui);
// assert(find_label(*ui, "Save File") != null);
// send_text(*ui, "sav");
// frame(*ui);
// assert(find_label(*ui, "Open File") == null);
// send_key(*ui, .ENTER);
// frame(*ui);
// assert(ran == 10 && !is_open(palette));
// ```
command_palette :: (ui: *UI_State, commands: [] Palette_Command, options: Palette_Options = .{}) -> Popup {
    request: Palette_Request;
    request.commands = commands;
    request.options = options;
    request.focused = ifx ui.focus then ui.focus.id else cast(u64) 0;

    popup_options: Popup_Options;
    popup_options.placement = .AT_POINT;
    popup_options.on_close = options.on_close;
    popup_options.style = .{ padding = 8, width = options.width };

    anchor := UI_Rect.{ max((ui.size.x - options.width) / 2, 0), options.top, options.width, 0 };
    overlay := open_overlay(ui, anchor, .POPUP, .POPUP, popup_options, *request, build_palette);

    return .{ ui, overlay.id };
}

#scope_file

Palette_Request :: struct {
    commands: [] Palette_Command;
    options: Palette_Options;
    focused: u64; // the node that had the keyboard focus before the palette took it, or 0
}

Palette_State :: struct {
    ui: *UI_State;
    overlay: u64;
    commands: [..] Palette_Command;
    query: Text_Edit;
    shown: [..] int; // indexes into `commands`: every one that matches
    lines: int; // how many show at once; the list scrolls past them
    list: *Node; // the scrolling list of lines
    selected: *Signal(int);
    revision: *Signal(int); // the list was made again
    focused: u64; // where the keyboard focus goes back to
}

Palette_Row :: struct {
    state: *Palette_State;
    command: int;
    position: int;
}

#scope_module

// Draw `text` with its top left at (`x`, `y`): the letters `query` matches in `hit`, the rest in `regular`. Returns the width.
draw_matched_text :: (ui: *UI_State, x: float, y: float, text: string, query: string, regular: Text_Style, hit: Text_Style) -> float {
    matched := palette_matches(text, query);
    start := 0;
    drawn := 0.0;

    for 0..text.count {
        if it < text.count && (it == start || matched[it] == matched[start]) continue;

        if it > start {
            piece := string.{ it - start, text.data + start };

            drawn += draw_text(ui, x + drawn, y, piece, ifx matched[start] then hit else regular);
        }

        start = it;
    }

    return drawn;
}

#scope_file

lower_ascii :: (c: u8) -> u8 {
    return ifx c >= #char "A" && c <= #char "Z" then c + 32 else c;
}

build_palette :: (data: *void, overlay: *Overlay) {
    request := cast(*Palette_Request) data;

    state := scoped_new(Palette_State);
    state.ui = overlay.ui;
    state.overlay = overlay.id;
    state.focused = request.focused;
    state.lines = max(request.options.lines, 1);
    state.selected = signal(0);
    state.revision = signal(0);
    overlay.keys = .{ palette_key, state };

    for request.commands {
        copy := it;
        copy.label = copy_string(it.label);
        copy.shortcut = copy_string(it.shortcut);
        array_add(*state.commands, copy);
    }

    on_cleanup(state, (state: *Palette_State) {
        // Unless the user or a command has put it somewhere else since.
        if !state.ui.focus {
            node := node_with_id(state.ui.root, state.focused);

            if node focus_node(state.ui, node);
        }

        for state.commands {
            free(it.label.data);
            free(it.shortcut.data);
        }

        array_free(state.commands);
        array_free(state.shown);
        free(*state.query);
    });

    refilter(state);
    set(state.selected, clamp(request.options.selected, 0, max(state.shown.count - 1, 0)));

    for column(.{ gap = 6 }) {
        field := text_field(*state.query, .{ placeholder = request.options.placeholder, on_change = handler(state, (state: *Palette_State) {
            set(state.selected, 0);
            refilter(state);
            preview_selected(state);
        }) });

        focus_node(overlay.ui, field);

        state.list = virtual_list(state, (state: *Palette_State) -> int {
            get(state.revision);
            return state.shown.count;
        }, (state: *Palette_State, index: int) -> u64 {
            // The key holds the line's place as well as its command, so a line that moves is built again.
            return (cast(u64) state.shown[index] << 20) | cast(u64) index;
        }, palette_row, .{ row_height = palette_row_height(), style = .{ height = palette_row_height() * min(max(state.shown.count, 1), state.lines) } });

        // A list that opens past its first lines starts scrolled to the highlighted one.
        state.list.scroll_y = max(peek(state.selected) - state.lines + 1, 0) * palette_row_height();

        // The list is as tall as its lines, up to `lines` of them.
        bind(state.list, state, (state: *Palette_State, list: *Node) {
            get(state.revision);

            style := list.style;

            style.height = palette_row_height() * min(max(state.shown.count, 1), state.lines);
            set_style(list, style);
        });
    }
}

node_with_id :: (node: *Node, id: u64) -> *Node {
    if !node || !id return null;
    if node.id == id return node;

    for node.children {
        found := node_with_id(it, id);

        if found return found;
    }

    return null;
}

// The height of one line of the list.
palette_row_height :: () -> float {
    t := theme();

    return round_half_up(t.font_size * 1.3) + 2 * (t.item_padding + 1);
}

// Scroll the list just far enough to show the highlighted line.
keep_selected_in_view :: (state: *Palette_State) {
    if state.list scroll_to_index(state.list, peek(state.selected));
}

palette_row :: (state: *Palette_State, item: *Each_Item) {
    row := scoped_new(Palette_Row);
    row.state = state;
    row.position = cast(int) (item.key & 0xFFFFF);
    row.command = cast(int) (item.key >> 20);

    command := state.commands[row.command];
    line := begin_container(.HORIZONTAL, .MENU_ITEM, .{ gap = 8, align = .CENTER, padding_x = 8, padding_y = theme().item_padding + 1, radius = theme().radius_small });

    line.pointer = true;
    line.on_click = handler(row, (row: *Palette_Row) {
        set(row.state.selected, row.position);
        run_selected(row.state);
    });

    set_label(line, command.label);

    bind(line, row, (row: *Palette_Row, line: *Node) {
        style := line.style;
        chosen := get(row.state.selected) == row.position;

        style.background = ifx chosen then theme().accent_soft else with_alpha(theme().surface_hover, 0.9 * interaction_of(line).hover_t);
        set_style(line, style);
        set_value(line, ifx chosen then "selected" else "");
    });

    line.animated = true;

    if command.icon != .NONE icon(command.icon, .{ size = theme().control_size - 1, muted = true });

    match_label(row.state, command.label);
    if command.shortcut.count shortcut_chip(command.shortcut);

    end_container(context.ui);
}

Match_Label :: struct {
    state: *Palette_State;
    text: string; // a command's label, which the palette keeps
}

// The command's label with the letters the query matched in semibold accent colour.
match_label :: (state: *Palette_State, text: string) -> *Node {
    data := scoped_new(Match_Label);
    data.state = state;
    data.text = text;

    node := widget(.LEAF, .CUSTOM, .{ grow = 1 });

    node.paint_data = data;
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        data := cast(*Match_Label) node.paint_data;
        t := theme();
        style := Text_Style.{ size = t.font_size };

        return .{ text_width(*ui.text, data.text, style), font_metrics(*ui.text, style.font, style.size).line_height };
    };

    node.paint = (ui: *UI_State, node: *Node) {
        data := cast(*Match_Label) node.paint_data;
        t := theme();
        query := contents(*data.state.query);
        regular := Text_Style.{ size = t.font_size, color = t.text };
        hit := Text_Style.{ font = .SANS_SEMIBOLD, size = t.font_size, color = t.accent };
        line := font_metrics(*ui.text, regular.font, regular.size).line_height;

        draw_matched_text(ui, node.rect.x, node.rect.y + (node.rect.h - line) / 2, data.text, query, regular, hit);
    };

    bind(node, data, (data: *Match_Label, node: *Node) {
        get(data.state.revision);
        invalidate_paint(node);
    });

    return node;
}

// Lists the commands that match the query, the first `lines` of them.
refilter :: (state: *Palette_State) {
    state.shown.count = 0;

    for state.commands {
        if palette_match(it.label, contents(*state.query)) array_add(*state.shown, it_index);
    }

    if peek(state.selected) >= state.shown.count set(state.selected, max(state.shown.count - 1, 0));

    set(state.revision, peek(state.revision) + 1);
}

// Tells the highlighted command it is highlighted.
preview_selected :: (state: *Palette_State) {
    at := peek(state.selected);
    if at < 0 || at >= state.shown.count return;

    command := state.commands[state.shown[at]];

    if command.on_preview.proc command.on_preview.proc(command.on_preview.data);
}

run_selected :: (state: *Palette_State) {
    at := peek(state.selected);
    if at < 0 || at >= state.shown.count return;

    command := state.commands[state.shown[at]];
    overlay := find_overlay(state.ui, state.overlay);

    if overlay close_overlay(overlay);
    if command.on_run.proc command.on_run.proc(command.on_run.data);
}

palette_key :: (data: *void, overlay: *Overlay, event: Input_Event) -> bool {
    state := cast(*Palette_State) data;

    if event.kind != .KEY return false;

    if event.key == .ENTER {
        run_selected(state);
        return true;
    }

    if event.key == .ARROW_DOWN || event.key == .ARROW_UP || event.key == .PAGE_DOWN || event.key == .PAGE_UP {
        step := ifx event.key == .ARROW_DOWN then 1 else ifx event.key == .ARROW_UP then -1 else ifx event.key == .PAGE_DOWN then state.lines else -state.lines;

        set(state.selected, clamp(peek(state.selected) + step, 0, max(state.shown.count - 1, 0)));
        keep_selected_in_view(state);
        preview_selected(state);

        return true;
    }

    return false;
}
