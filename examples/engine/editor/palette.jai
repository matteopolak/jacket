// The command palette (Ctrl+Shift+K): the library's `command_palette` over the editor's commands and the plugins'.
// The model (`palette_items`, `run_palette_item`) works without a window.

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

// What one line of the open palette runs.
Palette_Run :: struct {
    ed: *Editor;
    item: Palette_Item;
}

// The palette's state (`Editor.plugins.palette`).
Palette :: struct {
    open: bool;
    runs: [..] Palette_Run; // what the lines of the open palette run; fixed while it is open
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
        if palette_match(it.label, query) array_add(*items, .{ it.label, it.shortcut_text, it, null });
    }

    for *BUILTIN_COMMANDS {
        if palette_match(it.label, query) array_add(*items, .{ it.label, it.shortcut, null, it });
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

    palette.runs.count = 0;

    for palette_items(ed, "") array_add(*palette.runs, .{ ed, it });

    commands: [..] Palette_Command;
    commands.allocator = temp;

    for *palette.runs {
        array_add(*commands, .{ label = it.item.label, shortcut = it.item.shortcut, on_run = handler(it, (run: *Palette_Run) {
            run_palette_item(run.ed, run.item);
        }) });
    }

    palette.open = true;
    palette.popup = command_palette(ed.ui, commands, .{ lines = PALETTE_LINES, placeholder = "Type a command", on_close = handler(ed, (ed: *Editor) {
        ed.plugins.palette.open = false;
    }) });
}

// Closes the palette.
close_palette :: (ed: *Editor) {
    close_popup(ed.plugins.palette.popup);
    ed.plugins.palette.open = false;
}

// Releases the palette's lines.
free_palette :: (palette: *Palette) {
    array_free(palette.runs);
}
