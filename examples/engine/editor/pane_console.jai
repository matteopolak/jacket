// The console: the engine's log (`log("...")` anywhere in the game) as a virtualized list with a
// level icon, a frame stamp and the message per row; identical lines that follow each other fold into
// one row with a count. Toggles per level (with their counts), a search, Clear, Clear on Play and a
// details area with the full text of the selected row. It keeps to the newest line unless scrolled up.

// What the console shows.
Console_State :: struct {
    show_trace := true;
    show_info := true;
    show_warning := true;
    show_error := true;
    collapse := true; // fold identical lines that follow each other into one row
    clear_on_play: bool;
    follow := true; // keep the newest line in view
    selected: *u8; // the selected line (the address of its text names it, as lines move when the log is full)
    seen: s64; // log lines seen at the last frame, to notice new ones
    seen_last: *u8;
    scroll_pending: bool; // new lines came: the next frame scrolls to the newest
    was_playing: bool;

    rows: [..] Console_Row; // the rows as of `rows_rev`
    rows_rev: int = -1;
    details: Text_Edit;
    list: *Node;
    detail_signal: *Signal(int);
}

// One row of the console: a line, or several identical ones that follow each other.
Console_Row :: struct {
    first: s64; // index into the engine's log of the first line
    count: s32; // how many lines it stands for
}

// The names of the levels.
console_level_name :: (level: Log_Level) -> string {
    names :: string.["Debug", "Info", "Warning", "Error"];
    return names[cast(int) level];
}

// The icon of a level.
console_level_icon :: (level: Log_Level) -> Icon {
    if #complete level == {
        case .TRACE; return .DEBUG;
        case .WARNING; return .WARNING;
        case .ERROR; return .ERROR;
        case .INFO; return .INFO;
    }
}

// The colour of a level's lines.
level_color :: (level: Log_Level) -> Color {
    t := theme();

    if #complete level == {
        case .WARNING; return t.warning;
        case .ERROR; return t.error;
        case .TRACE; return t.text_muted;
        case .INFO; return t.accent;
    }
}

// Whether the console shows a level.
console_level_on :: (ed: *Editor, level: Log_Level) -> bool {
    state := *ed.console;

    if level == {
        case .TRACE; return state.show_trace;
        case .INFO; return state.show_info;
        case .WARNING; return state.show_warning;
        case .ERROR; return state.show_error;
    }

    return true;
}

// Whether the console shows a line: its level is on and the filter text, if any, is in it.
console_accepts :: (ed: *Editor, entry: Log_Entry) -> bool {
    if !console_level_on(ed, entry.level) return false;

    filter := contents(*ed.console_filter);
    if !filter.count return true;

    return contains(to_lower_copy(entry.text,, temp), to_lower_copy(filter,, temp));
}

// The indices into the engine's log of the lines the console shows, oldest first. Temporary storage.
console_lines :: (ed: *Editor) -> [..] s64 {
    lines: [..] s64;
    lines.allocator = temp;

    for entry, index: log_entries {
        if console_accepts(ed, entry) array_add(*lines, index);
    }

    return lines;
}

// How many lines of each level the log holds, whatever the console shows. Indexed by `Log_Level`.
console_counts :: () -> [4] s64 {
    counts: [4] s64;
    for log_entries counts[cast(int) it.level] += 1;
    return counts;
}

// The rows of the console: the shown lines, with identical neighbours folded into one row when
// `collapse` is on. Rebuilt only after the log or the filters changed.
console_rows :: (ed: *Editor) -> [] Console_Row {
    state := *ed.console;

    if state.rows_rev == ed.console_rev return state.rows;

    state.rows.count = 0;

    for index: console_lines(ed) {
        previous := state.rows.count - 1;

        if state.collapse && previous >= 0 {
            last := log_entries[state.rows[previous].first];
            entry := log_entries[index];

            if last.level == entry.level && last.text == entry.text {
                state.rows[previous].count += 1;
                continue;
            }
        }

        array_add(*state.rows, .{ index, 1 });
    }

    state.rows_rev = ed.console_rev;

    return state.rows;
}

// The index in the log of the selected line, or -1.
console_selected_index :: (ed: *Editor) -> s64 {
    state := *ed.console;
    if !state.selected return -1;

    for log_entries if it.text.data == state.selected return it_index;
    return -1;
}

// Selects the row at a place of the list (-1: nothing) and fills the details.
console_select :: (ed: *Editor, row_index: s64) {
    state := *ed.console;
    rows := console_rows(ed);

    if row_index < 0 || row_index >= rows.count {
        state.selected = null;
        set_contents(*state.details, "");
    } else {
        entry := log_entries[rows[row_index].first];
        state.selected = entry.text.data;
        set_contents(*state.details, console_details_text(entry, rows[row_index].count));
    }

    if state.detail_signal set(state.detail_signal, ifx state.selected then 1 else 0);

    console_changed(ed);
}

// What the details area shows for a line.
console_details_text :: (entry: Log_Entry, count: s32) -> string {
    head := tprint("% - frame %", console_level_name(entry.level), entry.frame);
    if count > 1 head = tprint("% - % times", head, count);
    return tprint("%\n%", head, entry.text);
}

// The text of a row, for copying.
console_row_text :: (entry: Log_Entry) -> string {
    return tprint("[%] %: %", entry.frame, console_level_name(entry.level), entry.text);
}

// The text of every shown row, one per line.
console_all_text :: (ed: *Editor) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for row, index: console_rows(ed) {
        text := console_row_text(log_entries[row.first]);
        if row.count > 1 text = tprint("% (x%)", text, row.count);
        print_to_builder(*builder, "%\n", text);
    }

    return builder_to_string(*builder,, temp);
}

// Puts text on the clipboard.
console_copy :: (ed: *Editor, text: string) {
    if ed.ui && ed.ui.hooks.clipboard_set ed.ui.hooks.clipboard_set(text);
}

// Tells the pane the rows changed.
console_changed :: (ed: *Editor) {
    ed.console_rev += 1;
    if ed.console_signal set(ed.console_signal, ed.console_rev);
}

// Empties the engine's log.
console_clear :: (ed: *Editor) {
    for log_entries Basic.free(it.text.data,, context.default_allocator);

    log_entries.count = 0;
    ed.console.selected = null;
    set_contents(*ed.console.details, "");
    ed.console.follow = true;
    console_changed(ed);
}

// Whether a scroll position is at the end of the content (a little slack for rounding).
console_at_end :: (scroll_y: float, content: float, view: float) -> bool {
    return content <= view || scroll_y >= content - view - 4;
}

// Decides whether the console follows the newest line from where the list is scrolled to.
console_follow_from_scroll :: (ed: *Editor, scroll_y: float, content: float, view: float) {
    ed.console.follow = console_at_end(scroll_y, content, view);
}

// Notices new log lines (the frame calls this) so the console redraws, keeps the newest line in
// view while following, and clears on Play.
console_poll :: (ed: *Editor) {
    state := *ed.console;
    last := ifx log_entries.count then log_entries[log_entries.count - 1].text.data else null;
    changed := state.seen != log_entries.count || state.seen_last != last;

    playing := is_playing(ed);

    if playing && !state.was_playing && state.clear_on_play {
        console_clear(ed);
        changed = false;
        last = null;
    }

    state.was_playing = playing;

    if state.list && !state.scroll_pending {
        state.follow = console_at_end(state.list.scroll_y, state.list.content.y, state.list.rect.h);
    }

    if changed {
        state.seen = log_entries.count;
        state.seen_last = last;
        console_changed(ed);
        if state.follow state.scroll_pending = true;
    } else if state.scroll_pending && state.list {
        scroll_to_index(state.list, console_rows(ed).count - 1);
        state.scroll_pending = false;
    }
}

// Frees what the console holds.
free_console :: (ed: *Editor) {
    array_free(ed.console.rows);
    free(*ed.console.details);
}

// --- Rows ---

CONSOLE_ROW_HEIGHT :: 22.0;

Row_Data :: struct {
    ed: *Editor;
    index: s64; // into the rows
}

row_entry :: (data: *Row_Data) -> *Log_Entry, s32 {
    rows := console_rows(data.ed);
    if data.index < 0 || data.index >= rows.count return null, 0;
    return *log_entries[rows[data.index].first], rows[data.index].count;
}

row_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Row_Data) node.paint_data;
    ed := data.ed;

    get(ed.console_signal);

    entry, count := row_entry(data);
    if !entry return;

    t := theme();
    interaction := interaction_of(node);
    selected := ed.console.selected == entry.text.data;
    r := node.rect;
    middle := r.y + r.h / 2;

    if !selected && !interaction.hovered && data.index % 2 == 1 draw_rect(ui, .{ r.x + 2, r.y, r.w - 4, r.h }, soft(t.surface_raised, 0.22), 4);

    draw_item_background(ui, .{ r.x + 2, r.y + 1, r.w - 4, r.h - 2 }, interaction.hovered, selected, true, 4);

    color := level_color(entry.level);

    draw_icon(ui, console_level_icon(entry.level), .{ r.x + 8, middle - 7, 14, 14 }, color);

    muted := Text_Style.{ font = .MONO, size = t.mono_size, color = t.text_muted };
    stamp := tprint("%", entry.frame);

    draw_text_middle(ui, r.x + 30, middle, stamp, muted);

    x := r.x + 30 + 52;
    right := r.x + r.w - 10;

    if count > 1 {
        badge := tprint("%", count);
        style := Text_Style.{ font = .SANS, size = caption_size(), color = t.accent_text };
        width := text_width(*ui.text, badge, style) + 10;
        pill := UI_Rect.{ right - width, middle - 8, width, 16 };

        draw_rect_gradient(ui, pill, with_alpha(t.accent, 0.95), with_alpha(t.accent, 0.7), 0, 8);
        draw_text_middle(ui, pill.x + 5, middle, badge, style);
        right = pill.x - 8;
    }

    first_line := entry.text;
    newline := find_index_from_left(first_line, #char "\n");

    if newline >= 0 first_line = slice(first_line, 0, newline);

    style := Text_Style.{ font = .MONO, size = t.mono_size, color = ifx entry.level == .TRACE then t.text_muted else t.text };

    draw_text_middle(ui, x, middle, elide(ui, first_line, style, right - x), style);
}

row_click :: (data: *Row_Data) {
    console_select(data.ed, data.index);
}

row_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    row := cast(*Row_Data) data;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT {
        console_select(row.ed, row.index);
        show_console_menu(row.ed, true);
    }
}

// The right-click menu of the console.
show_console_menu :: (ed: *Editor, on_row: bool) {
    if !ed.ui return;

    items: [..] Menu_Entry;
    items.allocator = temp;

    array_add(*items, .{ label = "Copy", icon = .COPY, shortcut = "Ctrl+C", enabled = on_row, on_select = handler(ed, (ed: *Editor) {
        index := console_selected_index(ed);
        if index >= 0 console_copy(ed, console_row_text(log_entries[index]));
    }) });
    array_add(*items, .{ label = "Copy all", icon = .COPY, on_select = handler(ed, (ed: *Editor) {
        console_copy(ed, console_all_text(ed));
    }) });
    array_add(*items, menu_separator());
    array_add(*items, .{ label = "Clear", icon = .TRASH, on_select = handler(ed, (ed: *Editor) {
        console_clear(ed);
    }) });

    context_menu(ed.ui, items, .{ min_width = 170 });
}

console_list_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    ed := cast(*Editor) data;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT {
        show_console_menu(ed, false);
    } else if event.kind == .KEY {
        rows := console_rows(ed);
        current := -1;
        index := console_selected_index(ed);

        for rows if it.first <= index current = it_index;

        if event.key == .ARROW_UP console_select(ed, max(current - 1, 0));
        else if event.key == .ARROW_DOWN console_select(ed, min(current + 1, rows.count - 1));
        else if primary_held(event.mods) && cast(u32) event.key == #char "C" && index >= 0 console_copy(ed, console_row_text(log_entries[index]));
        else return;

        if console_selected_index(ed) >= 0 {
            for rows if it.first <= console_selected_index(ed) current = it_index;
            scroll_to_index(node, current);
        }
    }
}

// --- Toolbar ---

Chip_Data :: struct {
    ed: *Editor;
    level: Log_Level;
    flag: *bool;
    icon: Icon;
    tint: Color;
    caption: string;
    tip: string;
    counted: bool; // the caption is the level's count
}

chip_text :: (data: *Chip_Data) -> string {
    if !data.counted return data.caption;

    count := console_counts()[cast(int) data.level];
    return ifx count > 999 then "999+" else tprint("%", count);
}

chip_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Chip_Data) node.paint_data;

    get(data.ed.console_signal);
    t := theme();
    interaction := interaction_of(node);
    on := data.flag.*;
    r := node.rect;

    fill := ifx on then with_alpha(data.tint, 0.13) else ifx interaction.hovered then with_alpha(t.text, 0.06) else with_alpha(t.text, 0.03);

    draw_rect(ui, r, fill, 6);

    draw_icon(ui, data.icon, .{ r.x + 6, r.y + r.h / 2 - 7, 14, 14 }, ifx on then data.tint else t.text_muted);

    text := chip_text(data);
    style := Text_Style.{ font = .SANS, size = t.font_size - 1, color = ifx on then t.text else t.text_muted };

    if text.count draw_text_middle(ui, r.x + 25, r.y + r.h / 2, text, style);
}

chip_click :: (data: *Chip_Data) {
    data.flag.* = !data.flag.*;
    console_changed(data.ed);
}

// A button that is on or off, with an icon and a caption (the count of a level).
console_chip :: (ed: *Editor, flag: *bool, icon: Icon, tint: Color, level: Log_Level, caption: string, counted: bool, tip: string) {
    data := scoped_new(Chip_Data);
    data.ed = ed;
    data.flag = flag;
    data.icon = icon;
    data.tint = tint;
    data.level = level;
    data.caption = caption;
    data.counted = counted;

    node := widget(.LEAF, .CUSTOM, .{ height = 22 });
    node.pointer = true;
    node.focusable = true;
    node.paint = chip_paint;
    node.paint_data = data;
    node.on_click = handler(data, chip_click);
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        data := cast(*Chip_Data) node.paint_data;

        get(data.ed.console_signal);
        text := chip_text(data);
        style := Text_Style.{ font = .SANS, size = theme().font_size - 1 };

        return .{ 25 + ifx text.count then text_width(*ui.text, text, style) + 8 else 3, 22 };
    };

    set_label(node, ifx counted then console_level_name(level) else caption);
    tooltip(node, tip);
}

console_filter_changed :: (ed: *Editor) {
    console_changed(ed);
}

console_toolbar :: (ed: *Editor) {
    state := *ed.console;
    t := theme();

    for row(.{ gap = 6, align = .CENTER }) {
        button("Clear", .{ icon = .TRASH, variant = .SUBTLE, tooltip = "Clear the log", on_click = handler(ed, (ed: *Editor) {
            console_clear(ed);
        }) });
        console_chip(ed, *state.clear_on_play, .PLAY, t.accent, .INFO, "Clear on Play", false, "Clear the log when Play starts");
        console_chip(ed, *state.collapse, .COLLAPSE_ALL, t.accent, .INFO, "Collapse", false, "Fold identical lines into one row");

        spacer();

        console_chip(ed, *state.show_trace, .DEBUG, level_color(.TRACE), .TRACE, "", true, "Debug messages");
        console_chip(ed, *state.show_info, .INFO, level_color(.INFO), .INFO, "", true, "Information");
        console_chip(ed, *state.show_warning, .WARNING, level_color(.WARNING), .WARNING, "", true, "Warnings");
        console_chip(ed, *state.show_error, .ERROR, level_color(.ERROR), .ERROR, "", true, "Errors");

        icon(.SEARCH, .{ size = theme().icon_size + 1, muted = true });

        for column(.{ width = 160 }) {
            text_field(*ed.console_filter, .{ placeholder = "Search", grow = 0, on_change = handler(ed, console_filter_changed) });
        }
    }
}

Console_Token :: struct {
    state: *Console_State;
    node: *Node;
}

// --- The pane ---

// Builds the console pane.
build_console_pane :: (ed: *Editor) {
    state := *ed.console;
    t := theme();

    state.detail_signal = signal(ifx state.selected then 1 else 0);

    token := scoped_new(Console_Token);
    token.state = state;

    on_cleanup(token, (token: *Console_Token) {
        if token.state.list == token.node token.state.list = null;
        token.state.detail_signal = null;
    });

    card := Node_Style.{ grow = 1, radius = t.radius, clip = true };

    for column(.{ grow = 1, gap = 6, padding = 8 }) {
        console_toolbar(ed);

        for column(card) {
            list := virtual_list(ed, (ed: *Editor) -> int {
                get(ed.console_signal);
                return max(console_rows(ed).count, 1);
            }, (ed: *Editor, index: int) -> u64 {
                return cast(u64) index;
            }, (ed: *Editor, item: *Each_Item) {
                get(ed.console_signal);
                index := peek(item.index);

                if !console_rows(ed).count {
                    for row(.{ height = CONSOLE_ROW_HEIGHT, gap = 8, padding_x = 10, align = .CENTER }) {
                        icon(.INFO, .{ size = theme().icon_size + 1, muted = true });
                        label("No messages", .{ muted = true });
                    }

                    return;
                }

                data := scoped_new(Row_Data);
                data.ed = ed;
                data.index = index;

                node := widget(.LEAF, .CUSTOM, .{ height = CONSOLE_ROW_HEIGHT });
                node.pointer = true;
                node.all_buttons = true;
                node.paint = row_paint;
                node.paint_data = data;
                node.on_input = .{ row_input, data };
                node.on_click = handler(data, row_click);
                entry := row_entry(data);
                if entry set_label(node, entry.text);
            }, .{ row_height = CONSOLE_ROW_HEIGHT, overscan = 4, style = .{ grow = 1 } });

            list.pointer = true;
            list.all_buttons = true;
            list.focusable = true;
            list.on_input = .{ console_list_input, ed };
            set_label(list, "console");
            token.node = list;
            state.list = list;
        }

        // The full text of the selected line; nothing while no line is selected.
        show(state, (state: *Console_State) -> bool {
            return state.detail_signal && get(state.detail_signal) != 0;
        }, (state: *Console_State) {
            t := theme();
            for column(.{ height = 84, background = with_alpha(t.text, 0.03), radius = t.radius, padding = 2, clip = true }) {
                text_editor(*state.details, .{ font = .MONO, read_only = true, grow = 1 });
            }
        });
    }
}
