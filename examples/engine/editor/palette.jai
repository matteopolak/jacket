// The command palette (Ctrl+Shift+K): a field that filters the editor's commands and the plugins' as you type. Enter
// runs the highlighted one. The model (`palette_items`, `run_palette_item`) works without a window.

// A command the editor itself offers in the palette.
Builtin_Command :: struct {
    label: string;
    shortcut: string;
    run: (ed: *Editor);
}

BUILTIN_COMMANDS :: Builtin_Command.[
    .{ "New Scene", "Ctrl+N", (ed: *Editor) {
        editor_new_scene(ed);
    } },
    .{ "Save Scene", "Ctrl+S", (ed: *Editor) {
        save_scene_clicked(ed);
    } },
    .{ "Undo", "Ctrl+Z", (ed: *Editor) {
        undo(ed);
    } },
    .{ "Redo", "Ctrl+Shift+Z", (ed: *Editor) {
        redo(ed);
    } },
    .{ "Play or Stop", "Ctrl+P", (ed: *Editor) {
        toggle_play(ed);
    } },
    .{ "Select All", "Ctrl+A", (ed: *Editor) {
        select_all(ed);
    } },
    .{ "Duplicate", "Ctrl+D", (ed: *Editor) {
        duplicate_selection(ed);
    } },
    .{ "Delete", "Del", (ed: *Editor) {
        delete_selection(ed);
    } },
    .{ "Frame Selection", "F", (ed: *Editor) {
        frame_selection(ed);
    } },
    .{ "Zoom In", ZOOM_IN_TEXT, (ed: *Editor) {
        editor_zoom_in(ed);
    } },
    .{ "Zoom Out", ZOOM_OUT_TEXT, (ed: *Editor) {
        editor_zoom_out(ed);
    } },
    .{ "Actual Size", ZOOM_RESET_TEXT, (ed: *Editor) {
        editor_zoom_reset(ed);
    } },
];

// One line of the palette: a plugin's command or one of the editor's.
Palette_Item :: struct {
    label: string; // not owned
    shortcut: string; // not owned
    command: *Plugin_Command;
    builtin: *Builtin_Command;
}

// The palette's state (`Editor.plugins.palette`).
Palette :: struct {
    open: bool;
    query: Text_Edit;
    selected: int; // the highlighted line
    items: [..] Palette_Item;
    revision: *Signal(int); // the list is built again when it changes
    serial: int; // how many times it changed
    popup: Popup;
}

// How many lines the palette shows.
PALETTE_LINES :: 10;

// The commands whose label holds the query's letters in order (case does not matter), the plugins' first and then the
// editor's, each group in registration order; every command for an empty query. In temporary storage.
palette_items :: (ed: *Editor, query: string) -> [..] Palette_Item {
    items: [..] Palette_Item;
    items.allocator = temp;

    for ed.plugins.commands {
        if matches_query(it.label, query) array_add(*items, .{ it.label, it.shortcut_text, it, null });
    }

    for *BUILTIN_COMMANDS {
        if matches_query(it.label, query) array_add(*items, .{ it.label, it.shortcut, null, it });
    }

    return items;
}

// Runs a line of the palette: a plugin's command is one undo step named after it.
run_palette_item :: (ed: *Editor, item: Palette_Item) {
    if item.command run_plugin_command(ed, item.command);
    else if item.builtin item.builtin.run(ed);
}

// Opens the palette over the editor, with an empty query.
open_palette :: (ed: *Editor) {
    palette := *ed.plugins.palette;

    if !ed.ui || palette.open return;

    set_contents(*palette.query, "");
    palette.selected = 0;
    palette.open = true;
    refresh_palette(ed);

    anchor := UI_Rect.{ ed.ui.size.x / 2 - 220, 48, 440, 0 };

    palette.popup = popup(ed.ui, anchor, ed, build_palette, .{ on_close = handler(ed, (ed: *Editor) {
        ed.plugins.palette.open = false;
    }) });
}

// Closes the palette.
close_palette :: (ed: *Editor) {
    close_palette_popup(ed);
    ed.plugins.palette.open = false;
}

// A key while the palette is open: arrows move the highlight, Enter runs it, Escape closes. Returns whether the key was
// the palette's.
palette_key :: (ed: *Editor, key: Key_Code) -> bool {
    palette := *ed.plugins.palette;
    if !palette.open return false;

    if key == .ESCAPE {
        close_palette(ed);
        return true;
    }

    if key == .ARROW_DOWN {
        palette.selected = min(palette.selected + 1, min(palette.items.count, PALETTE_LINES) - 1);
        bump_palette(ed);
        return true;
    }

    if key == .ARROW_UP {
        palette.selected = max(palette.selected - 1, 0);
        bump_palette(ed);
        return true;
    }

    if key == .ENTER {
        palette_confirmed(ed);
        return true;
    }

    return false;
}

// Releases the palette's text and lines.
free_palette :: (palette: *Palette) {
    free(*palette.query);
    array_free(palette.items);
}

// Remakes the lines from the query.
refresh_palette :: (ed: *Editor) {
    palette := *ed.plugins.palette;

    palette.items.count = 0;

    for palette_items(ed, contents(*palette.query)) {
        if palette.items.count >= PALETTE_LINES break;
        array_add(*palette.items, it);
    }

    palette.selected = clamp(palette.selected, 0, max(palette.items.count - 1, 0));
}

bump_palette :: (ed: *Editor) {
    palette := *ed.plugins.palette;

    palette.serial += 1;
    if palette.revision set(palette.revision, palette.serial);
}

palette_query_changed :: (ed: *Editor) {
    ed.plugins.palette.selected = 0;
    refresh_palette(ed);
    bump_palette(ed);
}

#scope_file

// Whether `query`'s letters appear in `label` in order.
matches_query :: (label: string, query: string) -> bool {
    at := 0;

    for query {
        if it == #char " " continue;

        found := false;

        while at < label.count {
            c := label[at];

            at += 1;

            if lower(c) == lower(it) {
                found = true;
                break;
            }
        }

        if !found return false;
    }

    return true;
}

lower :: (c: u8) -> u8 {
    return ifx c >= #char "A" && c <= #char "Z" then c + 32 else c;
}

palette_confirmed :: (ed: *Editor) {
    palette := *ed.plugins.palette;
    if palette.selected >= palette.items.count return;

    item := palette.items[palette.selected];

    close_palette(ed);
    run_palette_item(ed, item);
}

close_palette_popup :: (ed: *Editor) {
    close_popup(ed.plugins.palette.popup);
}

Palette_Row :: struct {
    ed: *Editor;
    item: Palette_Item;
}

palette_row_click :: (row: *Palette_Row) {
    close_palette(row.ed);
    run_palette_item(row.ed, row.item);
}

build_palette :: (ed: *Editor) {
    palette := *ed.plugins.palette;

    palette.revision = signal(0);

    for column(.{ gap = 6, padding = 8, width = 440 }) {
        field := text_field(*palette.query, .{ placeholder = "Type a command", on_change = handler(ed, palette_query_changed), on_submit = handler(ed, palette_confirmed) });

        focus_node(ed.ui, field);

        each(ed, (ed: *Editor) -> int {
            get(ed.plugins.palette.revision);
            return ed.plugins.palette.items.count;
        }, (ed: *Editor, index: int) -> u64 {
            return cast(u64) ed.plugins.palette.serial * 64 + cast(u64) index * 2 + ifx index == ed.plugins.palette.selected then 1 else 0;
        }, (ed: *Editor, item: *Each_Item) {
            palette := *ed.plugins.palette;
            index := cast(int) (item.key % 64) / 2;

            if index >= palette.items.count return;

            entry := scoped_new(Palette_Row);
            entry.ed = ed;
            entry.item = palette.items[index];

            line := row(.{ gap = 8, align = .CENTER, padding_x = 6, min_height = 26, radius = 4, background = ifx index == palette.selected then faded(theme().accent, 0.25) else Color.{} });

            line.node.pointer = true;
            line.node.on_click = handler(entry, palette_row_click);

            for line {
                label(entry.item.label, .{ grow = 1, padding = 0 });
                if entry.item.shortcut.count label(entry.item.shortcut, .{ muted = true, size = theme().font_size - 1, padding = 0 });
            }
        });
    }
}
