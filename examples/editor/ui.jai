// The editor's windows, built from `Extensions/UI` the way the engine editor builds its own: a title bar that holds the
// menus, a dock of panes (files, the editor, problems), a status bar, a command palette, and context menus on the tree,
// the tabs and the text. `build` runs once; what changes afterwards is a signal that a widget reads.

// The layout the editor starts with: the files on the left of the editor. Problems opens at the bottom only when it is
// asked for.
DEFAULT_LAYOUT :: #string END
{"areas":[{"root":{"axis":"horizontal","ratio":0.2,"first":{"tabs":["files"]},"second":{"tabs":["editor"]}}}]}
END

// Declare the whole editor. It runs once.
build :: (ed: *Editor) {
    ed.ui.on_key = .{ global_keys, ed };

    for group: 0..MAX_GROUPS - 1 {
        ed.group_panes[group] = .{ ed, group };

        ed.pane_keys[group] = memo(*ed.group_panes[group], (pane: *Group_Pane) -> u64 {
            id := get(pane.ed.shown[pane.group]);

            return id * 2 + (ifx get(pane.ed.line_numbers) then cast(u64) 1 else cast(u64) 0);
        });
    }

    dock_pane(ed.dock, "files", "Files", ed, build_files_pane);
    dock_pane(ed.dock, "editor", "Editor", ed, build_editor_groups);
    dock_pane(ed.dock, "problems", "Problems", ed, build_problems_pane);
    dock_pane(ed.dock, "terminal", "Terminal", ed, build_terminal_pane);
    dock_pane(ed.dock, "debug", "Debug", ed, build_debug_pane);
    dock_pane(ed.dock, "console", "Debug Console", ed, build_console_pane);
    dock_central(ed.dock, "editor");

    dock_panels(ed.dock);
    dock_surface(ed.dock, "files", .SIDEBAR);
    dock_surface(ed.dock, "editor", .NONE); // each editor group is its own panel
    dock_surface(ed.dock, "problems", .PANEL);
    dock_surface(ed.dock, "terminal", .PANEL);
    dock_surface(ed.dock, "debug", .SIDEBAR);
    dock_surface(ed.dock, "console", .PANEL);

    // The sidebar and the editor are one pane in their group: the sidebar has its own header, and the editor shows
    // only its document tabs.
    dock_hide_header(ed.dock, "files");
    dock_hide_header(ed.dock, "editor");

    // The layout is set before the panes are shown, so a pane that is closed is never built.
    layout := ed.config.layout;

    if !layout.count || dock_load(ed.dock, layout).count dock_load(ed.dock, DEFAULT_LAYOUT);

    // A layout lists the panes it shows; the problems pane stays closed unless the layout had it.
    for id: string.["problems", "terminal", "debug", "console"] {
        if !Str.contains(layout, tprint("\"%\"", id)) dock_close_pane(ed.dock, id);
    }

    // The editor groups come back as they were split. A layout from before groups had their own tree names a second
    // editor pane that no longer exists, which the dock leaves out.
    if ed.config.groups.count && split_tree_load(*ed.groups, ed.config.groups, MAX_GROUPS) == "" {
        set(ed.focus_group, split_leaves(*ed.groups)[0]);
    }

    restore_documents(ed);

    for column(.{ grow = 1 }) {
        build_title_bar(ed);

        show(ed, (ed: *Editor) -> bool {
            return get(ed.quick_open_open);
        }, quick_open_overlay);

        show(ed, (ed: *Editor) -> bool {
            return get(ed.debug_prompt_open);
        }, debug_prompt_overlay);

        show(ed, (ed: *Editor) -> bool {
            return get(ed.question) == .CLOSE_UNSAVED;
        }, close_question);

        show(ed, (ed: *Editor) -> bool {
            return get(ed.question) == .SAVE_OVER;
        }, save_over_question);

        dock_view(ed.dock);

        build_status_bar(ed);
    }
}

// Show the terminal, or hide it when it is shown. A first use starts a shell in the project folder.
toggle_terminal :: (ed: *Editor) {
    if dock_is_open(ed.dock, "terminal") {
        dock_close_pane(ed.dock, "terminal");
        return;
    }

    show_terminal(ed, ed.root);
}

// What the terminal pane shows: the shell's screen. The shell starts when the pane first opens.
build_terminal_pane :: (ed: *Editor) {
    ensure_terminal(ed, ed.root);

    if !ed.terminal_started return;

    terminal_view(*ed.terminal, .{ on_exit = handler(ed, (ed: *Editor) {
        ed.terminal_ended = true;
        dock_close_pane(ed.dock, "terminal");
    }) });
}

// Show a pane in the bottom panel: beside the panes already there, or under the editor.
show_panel :: (ed: *Editor, id: string) {
    if dock_is_open(ed.dock, id) {
        dock_select(ed.dock, id);
        return;
    }

    for other: string.["problems", "terminal", "console"] {
        if other != id && dock_is_open(ed.dock, other) {
            dock_move(ed.dock, id, other, .CENTER);
            dock_select(ed.dock, id);
            return;
        }
    }

    dock_move(ed.dock, id, "editor", .BOTTOM);
}

// Show or hide a pane that has a button on the activity bar.
toggle_pane :: (ed: *Editor, id: string) {
    if dock_is_open(ed.dock, id) {
        dock_close_pane(ed.dock, id);
        return;
    }

    if id == "files" dock_move(ed.dock, id, "editor", .LEFT);
    else show_panel(ed, id);
}

// Keep the dock's layout in the configuration. Call it while the UI is alive, before the configuration is saved.
save_layout :: (ed: *Editor) {
    if !ed.dock return;

    free(ed.config.layout.data);
    ed.config.layout = dock_save(ed.dock);

    free(ed.config.groups.data);
    ed.config.groups = split_tree_save(*ed.groups);

    save_group_files(ed);
}

// Put every pane back where the default layout has it.
reset_layout :: (ed: *Editor) {
    dock_load(ed.dock, DEFAULT_LAYOUT);
}

// The name of the key that the shortcuts use: Cmd on macOS, Ctrl elsewhere.
primary_name :: () -> string {
    #if OS == .MACOS return "Cmd";
    else return "Ctrl";
}

// The text of a shortcut with a letter, such as "Cmd+Shift+S".
letter_shortcut :: (letter: u8, shift: bool, alt := false) -> string {
    return tprint("%+%%%", primary_name(), ifx shift then "Shift+" else "", ifx alt then "Alt+" else "", string.{ 1, *letter });
}

// The modifiers that make a letter a shortcut: Cmd on macOS and Ctrl elsewhere.
primary_mods :: (shift := false) -> Modifiers {
    mods := Modifiers.{ shift = shift };

    #if OS == .MACOS mods.super = true;
    else mods.ctrl = true;

    return mods;
}

// --- Title bar and menus ---

// The menu bar is the window's title bar: it clears the system's buttons, the title sits in the middle and the empty
// space drags the window.
build_title_bar :: (ed: *Editor) {
    menus := Menu_Bar_Menu.[
        .{ label = "File", fill = fill_file_menu, data = ed },
        .{ label = "Edit", fill = fill_edit_menu, data = ed },
        .{ label = "View", fill = fill_view_menu, data = ed },
        .{ label = "Go", fill = fill_go_menu, data = ed },
        .{ label = "Debug", fill = fill_debug_menu, data = ed },
    ];

    bar := row(.{ align = .CENTER, background = theme().background });

    // The whole row is the window's title bar, so a drag or a double click on its title or its gaps reaches the window.
    mark_window_drag(bar.node);

    for bar {
        title_leading_inset();
        menu_bar(menus);
        title_drag_area();

        label(ed, title_text, .{ muted = true, size = small_size() });

        title_drag_area();

        button("", .{ variant = .SUBTLE, icon = .SEARCH, tooltip = tprint("Command Palette (%)", letter_shortcut(#char "P", true)), on_click = handler(ed, open_palette) });
        window_controls();
    }
}

// The title: the open file and the folder.
title_text :: (ed: *Editor) -> string {
    get(ed.root_rev);

    folder := file_name_of(ed.root);
    doc := active_document(ed);

    if doc return tprint("%  —  %", doc.name, folder);

    return tprint("%  —  Jacket editor", folder);
}

// One action of the menus that the native menu model also lists: the menu item runs through the key path, like a shortcut.
Menu_Action :: struct {
    ed: *Editor;
    action: u16;
}

run_menu_action :: (item: *Menu_Action) {
    send_menu_action(item.ed.ui, editor_menus, item.action);
}

// The icon of a menu action in the native model.
menu_icon :: (action: u16) -> Icon {
    if action == {
        case 1; return .FOLDER_OPEN;
        case 2; return .FOLDER;
        case 3; return .SAVE;
        case 4; return .SAVE;
        case 5; return .CLOSE;
        case 6; return .UNDO;
        case 7; return .REDO;
        case 9; return .COPY;
        case 12; return .SEARCH;
        case 13; return .GRID;
    }

    return .NONE;
}

// Add the actions of the native menu model that belong to the menu `name`, with a rule between its groups.
fill_from_model :: (ed: *Editor, name: string, items: *[..] Menu_Entry) {
    for *editor_menus {
        if it.menu != name || it.action >= ed.menu_actions.count continue;

        if it.action == 3 || it.action == 5 || it.action == 8 || it.action == 11 array_add(items, menu_separator());

        slot := *ed.menu_actions[it.action];

        slot.ed = ed;
        slot.action = it.action;

        array_add(items, .{ label = it.title, icon = menu_icon(it.action), shortcut = letter_shortcut(it.key, it.shift), on_select = handler(slot, run_menu_action) });
    }
}

fill_file_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    fill_from_model(ed, "File", items);
    array_add(items, menu_separator());
    array_add(items, .{ label = "New File…", icon = .FILE, on_select = handler(ed, (ed: *Editor) {
        set_target(ed, ed.root, true);
        begin_new_entry(ed, false);
    }) });
    array_add(items, .{ label = "New Folder…", icon = .FOLDER, on_select = handler(ed, (ed: *Editor) {
        set_target(ed, ed.root, true);
        begin_new_entry(ed, true);
    }) });
}

fill_edit_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    fill_from_model(ed, "Edit", items);
    array_add(items, menu_separator());
    array_add(items, .{ label = "Format Document", icon = .SORT, shortcut = letter_shortcut(#char "F", true), on_select = handler(ed, format_document) });
}

fill_view_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    fill_from_model(ed, "View", items);
    array_add(items, menu_separator());
    array_add(items, .{ label = "Split Editor", icon = .ARROW_RIGHT, shortcut = letter_shortcut(#char "\\", false), on_select = handler(ed, split_editor) });
    array_add(items, .{ label = "Split Editor Down", icon = .ARROW_DOWN, on_select = handler(ed, split_editor_down) });
    array_add(items, .{ label = "Move Tab to Next Group", shortcut = letter_shortcut(#char "\\", false, true), on_select = handler(ed, move_to_other_group) });
    array_add(items, .{ label = "Close Editor Group", enabled = split_count(*ed.groups) > 1, on_select = handler(ed, close_group) });
    array_add(items, .{ label = "Command Palette…", icon = .SEARCH, shortcut = letter_shortcut(#char "P", true), on_select = handler(ed, open_palette) });
    array_add(items, .{ label = "Explorer", icon = .FOLDER, shortcut = letter_shortcut(#char "B", false), on_select = handler(ed, (ed: *Editor) {
        toggle_pane(ed, "files");
    }) });
    array_add(items, .{ label = "Problems", icon = .WARNING, shortcut = letter_shortcut(#char "M", true), on_select = handler(ed, (ed: *Editor) {
        toggle_pane(ed, "problems");
    }) });
    array_add(items, .{ label = "Terminal", icon = .TERMINAL, shortcut = "Ctrl+`", on_select = handler(ed, toggle_terminal) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Zoom In", icon = .PLUS, shortcut = letter_shortcut(#char "=", false), on_select = handler(ed, zoom_in) });
    array_add(items, .{ label = "Zoom Out", icon = .MINUS, shortcut = letter_shortcut(#char "-", false), on_select = handler(ed, zoom_out) });
    array_add(items, .{ label = "Actual Size", shortcut = letter_shortcut(#char "0", false), on_select = handler(ed, zoom_reset) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Reset Layout", on_select = handler(ed, reset_layout) });
}

fill_go_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;
    language := ed.language.ready && !ed.language.failed;

    array_add(items, .{ label = "Go to Definition", icon = .ARROW_RIGHT, shortcut = "F12", enabled = language, on_select = handler(ed, (ed: *Editor) {
        language_request(ed, "textDocument/definition");
    }) });
    array_add(items, .{ label = "Go Back", icon = .ARROW_LEFT, shortcut = "Alt+Left", enabled = ed.back_path.count > 0, on_select = handler(ed, go_back) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Show Hover", icon = .INFO, shortcut = "F1", enabled = language, on_select = handler(ed, (ed: *Editor) {
        language_request(ed, "textDocument/hover");
    }) });
    array_add(items, .{ label = "Trigger Completion", shortcut = "Ctrl+Space", enabled = language, on_select = handler(ed, (ed: *Editor) {
        completion_request(ed);
    }) });
}

fill_debug_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;
    idle := !debugging(ed);
    paused := stopped(ed);

    array_add(items, .{ label = ifx paused then "Continue" else "Start Debugging", icon = .PLAY, shortcut = "F5", enabled = idle || paused, on_select = handler(ed, start_debugging) });
    array_add(items, .{ label = "Stop Debugging", icon = .STOP, shortcut = "Shift+F5", enabled = !idle, on_select = handler(ed, stop_debugging) });
    array_add(items, .{ label = "Restart Debugging", enabled = !idle, on_select = handler(ed, restart_debugging) });
    array_add(items, .{ label = "Pause", icon = .PAUSE, shortcut = "F6", enabled = ed.debugger.client.phase == .RUNNING, on_select = handler(ed, pause_debugging) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Step Over", icon = .STEP, shortcut = "F10", enabled = paused, on_select = handler(ed, step_over) });
    array_add(items, .{ label = "Step Into", icon = .ARROW_DOWN, shortcut = "F11", enabled = paused, on_select = handler(ed, step_in) });
    array_add(items, .{ label = "Step Out", icon = .ARROW_UP, shortcut = "Shift+F11", enabled = paused, on_select = handler(ed, step_out) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Toggle Breakpoint", shortcut = "F9", on_select = handler(ed, toggle_breakpoint_at_caret) });
    array_add(items, .{ label = "Breakpoint Condition…", shortcut = "Shift+F9", on_select = handler(ed, edit_condition) });
    array_add(items, .{ label = "Add Watch…", on_select = handler(ed, ask_watch) });
    array_add(items, .{ label = "Evaluate at Caret", enabled = paused, on_select = handler(ed, evaluate_at_caret) });
    array_add(items, .{ label = "Show Debugger", on_select = handler(ed, show_debugger) });
    array_add(items, .{ label = "Show Debug Console", on_select = handler(ed, (ed: *Editor) {
        show_panel(ed, "console");
    }) });
}

// Return to where the last go to definition started.
go_back :: (ed: *Editor) {
    if !ed.back_path.count return;

    doc := open_document(ed, ed.back_path);

    if !doc return;

    at := min(ed.back_cursor, doc.edit.buffer.length);

    select_range(doc, at, at);
}

// --- The command palette ---

// A command of the palette.
Editor_Command :: struct {
    label: string;
    icon: Icon;
    letter: u8; // the shortcut's letter, with the primary key; 0 for none
    shift: bool;
    alt: bool;
    keys: string; // the shortcut's text when it is not a letter
    run: (ed: *Editor);
}

EDITOR_COMMANDS :: Editor_Command.[
    .{ label = "Open File…", icon = .FOLDER_OPEN, letter = #char "O", run = (ed: *Editor) {
        request_path(ed, ed.ui, .OPEN);
    } },
    .{ label = "Open Folder…", icon = .FOLDER, letter = #char "O", shift = true, run = (ed: *Editor) {
        request_path(ed, ed.ui, .FOLDER);
    } },
    .{ label = "Save", icon = .SAVE, letter = #char "S", run = (ed: *Editor) {
        save_document(ed);
    } },
    .{ label = "Save As…", icon = .SAVE, letter = #char "S", shift = true, run = (ed: *Editor) {
        request_path(ed, ed.ui, .SAVE);
    } },
    .{ label = "Close Tab", icon = .CLOSE, letter = #char "W", run = (ed: *Editor) {
        close_active(ed);
    } },
    .{ label = "New File…", icon = .FILE, run = (ed: *Editor) {
        set_target(ed, ed.root, true);
        begin_new_entry(ed, false);
    } },
    .{ label = "New Folder…", icon = .FOLDER, run = (ed: *Editor) {
        set_target(ed, ed.root, true);
        begin_new_entry(ed, true);
    } },
    .{ label = "Split Editor", icon = .ARROW_RIGHT, letter = #char "\\", run = (ed: *Editor) {
        split_editor(ed);
    } },
    .{ label = "Split Editor Down", icon = .ARROW_DOWN, run = (ed: *Editor) {
        split_editor_down(ed);
    } },
    .{ label = "Move Tab to Next Group", icon = .ARROW_RIGHT, letter = #char "\\", alt = true, run = (ed: *Editor) {
        move_to_other_group(ed);
    } },
    .{ label = "Close Editor Group", icon = .CLOSE, run = (ed: *Editor) {
        close_group(ed);
    } },
    .{ label = "Find", icon = .SEARCH, letter = #char "F", run = (ed: *Editor) {
        set(ed.search_open, true);
    } },
    .{ label = "Toggle Line Numbers", icon = .GRID, letter = #char "L", run = (ed: *Editor) {
        set(ed.line_numbers, !peek(ed.line_numbers));
    } },
    .{ label = "Format Document", icon = .SORT, letter = #char "F", shift = true, run = (ed: *Editor) {
        format_document(ed);
    } },
    .{ label = "Go to Definition", icon = .ARROW_RIGHT, keys = "F12", run = (ed: *Editor) {
        language_request(ed, "textDocument/definition");
    } },
    .{ label = "Go Back", icon = .ARROW_LEFT, keys = "Alt+Left", run = (ed: *Editor) {
        go_back(ed);
    } },
    .{ label = "Rename Symbol", icon = .ARROW_RIGHT, keys = "F2", run = (ed: *Editor) {
        begin_symbol_rename(ed);
    } },
    .{ label = "Show Hover", icon = .INFO, keys = "F1", run = (ed: *Editor) {
        language_request(ed, "textDocument/hover");
    } },
    .{ label = "Trigger Completion", keys = "Ctrl+Space", run = (ed: *Editor) {
        completion_request(ed);
    } },
    .{ label = "Start Debugging / Continue", icon = .PLAY, keys = "F5", run = (ed: *Editor) {
        start_debugging(ed);
    } },
    .{ label = "Stop Debugging", icon = .STOP, keys = "Shift+F5", run = (ed: *Editor) {
        stop_debugging(ed);
    } },
    .{ label = "Restart Debugging", run = (ed: *Editor) {
        restart_debugging(ed);
    } },
    .{ label = "Pause", icon = .PAUSE, keys = "F6", run = (ed: *Editor) {
        pause_debugging(ed);
    } },
    .{ label = "Step Over", icon = .STEP, keys = "F10", run = (ed: *Editor) {
        step_over(ed);
    } },
    .{ label = "Step Into", icon = .ARROW_DOWN, keys = "F11", run = (ed: *Editor) {
        step_in(ed);
    } },
    .{ label = "Step Out", icon = .ARROW_UP, keys = "Shift+F11", run = (ed: *Editor) {
        step_out(ed);
    } },
    .{ label = "Toggle Breakpoint", keys = "F9", run = (ed: *Editor) {
        toggle_breakpoint_at_caret(ed);
    } },
    .{ label = "Breakpoint Condition…", keys = "Shift+F9", run = (ed: *Editor) {
        edit_condition(ed);
    } },
    .{ label = "Add Watch…", run = (ed: *Editor) {
        ask_watch(ed);
    } },
    .{ label = "Evaluate at Caret", run = (ed: *Editor) {
        evaluate_at_caret(ed);
    } },
    .{ label = "Show Debugger", run = (ed: *Editor) {
        show_debugger(ed);
    } },
    .{ label = "Show Debug Console", run = (ed: *Editor) {
        show_panel(ed, "console");
    } },
    .{ label = "Zoom In", icon = .PLUS, letter = #char "=", run = (ed: *Editor) {
        zoom_in(ed);
    } },
    .{ label = "Zoom Out", icon = .MINUS, letter = #char "-", run = (ed: *Editor) {
        zoom_out(ed);
    } },
    .{ label = "Actual Size", letter = #char "0", run = (ed: *Editor) {
        zoom_reset(ed);
    } },
    .{ label = "Show Problems", icon = .WARNING, run = (ed: *Editor) {
        dock_select(ed.dock, "problems");
    } },
    .{ label = "Show Files", icon = .FOLDER, run = (ed: *Editor) {
        dock_select(ed.dock, "files");
    } },
    .{ label = "Reset Layout", run = (ed: *Editor) {
        reset_layout(ed);
    } },
    .{ label = "Preferences: Color Theme", icon = .GEAR, run = (ed: *Editor) {
        open_theme_picker(ed);
    } },
];

// What a line of the palette runs.
Palette_Run :: struct {
    ed: *Editor;
    command: *Editor_Command;
}

// Open the palette over the window.
open_palette :: (ed: *Editor) {
    commands: [..] Palette_Command;
    commands.allocator = temp;

    for *EDITOR_COMMANDS {
        run := *ed.palette_runs[it_index];

        run.ed = ed;
        run.command = it;

        shortcut := it.keys;
        if it.letter shortcut = letter_shortcut(it.letter, it.shift, it.alt);

        array_add(*commands, .{ label = it.label, shortcut = shortcut, icon = it.icon, on_run = handler(run, (run: *Palette_Run) {
            run.command.run(run.ed);
        }) });
    }

    command_palette(ed.ui, commands, .{ placeholder = "Type a command", lines = 10 });
}

// --- Zoom ---

// Make the whole interface this big (1 is the normal size) and keep it in the configuration.
set_editor_zoom :: (ed: *Editor, zoom: float) {
    set_zoom(ed.ui, zoom);
    ed.config.ui_zoom = ui_zoom(ed.ui);
}

// Zoom In, Zoom Out and Actual Size: the next step up or down, and the normal size.
zoom_in :: (ed: *Editor) {
    set_editor_zoom(ed, stepped_zoom(ui_zoom(ed.ui), true));
}

zoom_out :: (ed: *Editor) {
    set_editor_zoom(ed, stepped_zoom(ui_zoom(ed.ui), false));
}

zoom_reset :: (ed: *Editor) {
    set_editor_zoom(ed, 1);
}

// --- Shortcuts ---

// Shortcuts that work wherever the focus is: Cmd or Ctrl with S, W, O, F, L, P, the zoom keys (+, -, 0) and the language keys.
// It sees keys before the focused widget and returns true for the ones it used.
global_keys :: (data: *void, ui: *UI_State, event: Input_Event) -> bool {
    ed := cast(*Editor) data;

    if event.kind != .KEY || event.repeat return false;

    close_mouse_hover(ed);

    zoom, was_zoom := zoom_after_key(ui_zoom(ui), event.key, event.mods);

    if was_zoom {
        set_editor_zoom(ed, zoom);
        return true;
    }

    // Where Ctrl is the editor's modifier it is the shell's too: a terminal with the keyboard keeps it.
    #if OS != .MACOS {
        if event.mods.ctrl && !event.mods.shift && event.key != cast(Key_Code) #char "`" && ui.focus && ui.focus.label == "terminal" return false;
    }

    // Windows reports AltGr, which types characters, as Ctrl+Alt: with Alt only the shortcut that asks for it is one.
    alt_typing := false;

    #if OS != .MACOS alt_typing = event.mods.alt && event.key != cast(Key_Code) #char "\\";

    if primary_held(event.mods) && !alt_typing {
        if event.key == {
            case cast(Key_Code) #char "S";
                if event.mods.shift request_path(ed, ui, .SAVE);
                else save_document(ed);

                return true;
            case cast(Key_Code) #char "W";
                close_active(ed);
                return true;
            case cast(Key_Code) #char "O";
                request_path(ed, ui, ifx event.mods.shift then .FOLDER else .OPEN);
                return true;
            case cast(Key_Code) #char "F";
                if event.mods.shift format_document(ed);
                else set(ed.search_open, !peek(ed.search_open));

                return true;
            case cast(Key_Code) #char "L";
                set(ed.line_numbers, !peek(ed.line_numbers));
                return true;
            case cast(Key_Code) #char "B";
                toggle_pane(ed, "files");
                return true;
            case cast(Key_Code) #char "\\";
                if event.mods.alt move_to_other_group(ed);
                else split_editor(ed);

                return true;
            case cast(Key_Code) #char "M";
                if event.mods.shift {
                    toggle_pane(ed, "problems");
                    return true;
                }
            case cast(Key_Code) #char "P";
                if event.mods.shift {
                    open_palette(ed);
                    return true;
                }
        }
    }

    if event.key == {
        case .F5;
            if event.mods.shift stop_debugging(ed);
            else start_debugging(ed);

            return true;
        case .F6;
            pause_debugging(ed);
            return true;
        case .F9;
            if event.mods.shift edit_condition(ed);
            else toggle_breakpoint_at_caret(ed);

            return true;
        case .F10;
            step_over(ed);
            return true;
        case .F11;
            if event.mods.shift step_out(ed);
            else step_in(ed);

            return true;
        case;
    }

    if event.key == .F2 {
        begin_symbol_rename(ed);
        return true;
    }

    if event.key == .ESCAPE {
        set(ed.search_open, false);
        set(ed.quick_open_open, false);
        set(ed.debug_prompt_open, false);
        set(ed.question, Question.NONE);
        clear_language_popup(ed);
    }

    language_key(ed, event);

    return false;
}

// --- The prompt ---

// The path prompt: it stands in for a native dialog that the system cannot show.
quick_open_overlay :: (ed: *Editor) {
    t := theme();

    for row(.{ padding_x = 10, padding_y = 6, gap = 8, align = .CENTER, background = t.surface_raised }) {
        icon(.CHEVRON_RIGHT, .{ size = t.icon_size, muted = true });

        label(ed, (ed: *Editor) -> string {
            kind := get(ed.prompt_kind);

            if kind == .SAVE return "Save as (absolute, or relative to the folder)";
            if kind == .FOLDER return "Open folder";

            return "Open file (absolute, or relative to the folder)";
        }, .{ muted = true });

        field := text_field(*ed.quick_open_path, .{ placeholder = "path/to/file.jai", grow = 1, on_submit = handler(ed, submit_prompt) });

        focus_node(context.ui, field);

        button("", .{ variant = .SUBTLE, icon = .CLOSE, tooltip = "Cancel (Escape)", on_click = handler(ed, (ed: *Editor) {
            set(ed.quick_open_open, false);
        }) });
    }
}

submit_prompt :: (ed: *Editor) {
    path := contents(*ed.quick_open_path);
    if !path.count return;

    // The native dialogs ask this themselves.
    if peek(ed.prompt_kind) == .SAVE {
        full := absolute_path(ifx is_absolute(path) then path else tprint("%/%", ed.root, path));
        doc := active_document(ed);

        if doc && full != doc.path && file_exists(full) && full != ed.replace_asked {
            free(ed.replace_asked);
            ed.replace_asked = copy_string(full);
            set_status(ed, tprint("% exists: press Enter again to replace it", file_name_of(full)));
            return;
        }

        free(ed.replace_asked);
        ed.replace_asked = "";
    }

    if use_selected_path(ed, peek(ed.prompt_kind), path) {
        set(ed.quick_open_open, false);
        set_contents(*ed.quick_open_path, "");
    }
}

// The condition of the breakpoint that `edit_condition` named.
debug_prompt_overlay :: (ed: *Editor) {
    t := theme();

    for row(.{ padding_x = 10, padding_y = 6, gap = 8, align = .CENTER, background = t.surface_raised }) {
        icon(.CHEVRON_RIGHT, .{ size = t.icon_size, muted = true });
        label(ed, (ed: *Editor) -> string {
            get(ed.debug_prompt_open);

            return ifx ed.debugger.prompt == .WATCH then "Watch" else "Stop only when";
        }, .{ muted = true });

        field := text_field(*ed.debugger.prompt_text, .{ placeholder = "an expression, such as i == 3", grow = 1, on_submit = handler(ed, submit_debug_prompt) });

        focus_node(context.ui, field);

        button("", .{ variant = .SUBTLE, icon = .CLOSE, tooltip = "Cancel (Escape)", on_click = handler(ed, (ed: *Editor) {
            set(ed.debug_prompt_open, false);
        }) });
    }
}

// --- Questions ---

close_question :: (ed: *Editor) {
    for row(.{ padding_x = 10, padding_y = 6, gap = 8, align = .CENTER, background = theme().surface_raised }) {
        label("Some files have unsaved changes.", .{ grow = 1, weight = .SEMIBOLD, strong = true });
        button("Save all", .{ variant = .PRIMARY, on_click = handler(ed, save_all_and_close) });
        button("Discard changes", .{ on_click = handler(ed, discard_and_close) });
        button("Cancel", .{ variant = .SUBTLE, on_click = handler(ed, (ed: *Editor) {
            set(ed.question, Question.NONE);
        }) });
    }
}

save_over_question :: (ed: *Editor) {
    for row(.{ padding_x = 10, padding_y = 6, gap = 8, align = .CENTER, background = theme().surface_raised }) {
        label(ed, (ed: *Editor) -> string {
            for ed.docs if it.id == ed.asked_doc return tprint("% changed on disk since it was read.", it.name);

            return "The file changed on disk.";
        }, .{ grow = 1, weight = .SEMIBOLD, strong = true });

        button("Overwrite", .{ variant = .PRIMARY, on_click = handler(ed, (ed: *Editor) {
            answer_save_over(ed, true);
        }) });
        button("Reload from disk", .{ on_click = handler(ed, (ed: *Editor) {
            answer_save_over(ed, false);
        }) });
        button("Cancel", .{ variant = .SUBTLE, on_click = handler(ed, (ed: *Editor) {
            set(ed.question, Question.NONE);
        }) });
    }
}

// --- The files pane ---

// The folder's name and a few buttons over the tree.
build_files_pane :: (ed: *Editor) {
    for column(.{ grow = 1 }) {
        for row(.{ gap = 2, padding_x = 10, padding_y = 4, align = .CENTER }) {
            icon(.FOLDER_OPEN, .{ size = theme().control_size - 1, color = icon_tint(.FOLDER) });

            name := label(ed, (ed: *Editor) -> string {
                get(ed.root_rev);
                return file_name_of(ed.root);
            }, .{ grow = 1, weight = .SEMIBOLD, strong = true });

            bind(name, ed, (ed: *Editor, node: *Node) {
                get(ed.root_rev);
                tooltip(node, ed.root);
            });

            button("", .{ variant = .SUBTLE, icon = .FILE, tooltip = "New File", on_click = handler(ed, (ed: *Editor) {
                set_target(ed, ed.root, true);
                begin_new_entry(ed, false);
            }) });
            button("", .{ variant = .SUBTLE, icon = .FOLDER, tooltip = "New Folder", on_click = handler(ed, (ed: *Editor) {
                set_target(ed, ed.root, true);
                begin_new_entry(ed, true);
            }) });
            button("", .{ variant = .SUBTLE, icon = .REFRESH, tooltip = "Refresh", on_click = handler(ed, mark_tree_dirty) });
            button("", .{ variant = .SUBTLE, icon = .COLLAPSE_ALL, tooltip = "Collapse All", on_click = handler(ed, collapse_all) });
        }

        // Only the rows in view exist, so a folder of ten thousand files costs what a screenful does.
        ed.tree_list = tree_view(file_tree_model(ed));

        // The row for a name is brought into view once the tree has listed it.
        effect(ed, (ed: *Editor) {
            get(ed.entry_rev);

            if ed.entry_mode != .NONE after(0, handler(ed, (ed: *Editor) {
                if ed.entry_mode != .NONE && ed.tree_list scroll_to(ed.tree_list, ed.entry_key);
            }));
        });
    }
}

collapse_all :: (ed: *Editor) {
    for ed.expanded free(it.data);

    array_reset(*ed.expanded);
    bump(ed.expanded_rev);
    mark_tree_dirty(ed);
}

// The file tree as `tree_view` shows it: a row for each entry of `ed.tree`, keyed by a hash of its path.
file_tree_model :: (ed: *Editor) -> Tree_Model {
    model := Tree_Model.{ data = ed };

    model.count = (data: *void) -> int {
        ed := cast(*Editor) data;

        get(ed.tree_rev);
        if ed.tree_dirty rebuild_tree(ed);

        return ed.tree.count;
    };

    model.item = (data: *void, index: int) -> Tree_Item {
        ed := cast(*Editor) data;
        entry := ed.tree[index];

        if entry.editing {
            name := ifx ed.entry_mode == .RENAME then file_name_of(ed.target_path) else "";
            icon := file_icon(name, entry.is_directory);

            return .{ key = ed.entry_key, depth = entry.depth, icon = icon, icon_color = icon_tint(icon), edit = *ed.entry_name, error = get(ed.entry_error) };
        }

        icon := file_icon(entry.name, entry.is_directory);

        return .{ key = entry_key(entry.path, entry.is_directory), label = entry.name, description = ifx entry.is_directory then "folder" else "file", depth = entry.depth, icon = icon, open_icon = ifx entry.is_directory then Icon.FOLDER_OPEN else .NONE, icon_color = file_tint(entry.name, entry.is_directory), expandable = entry.is_directory };
    };

    model.selected = (data: *void, key: u64) -> bool {
        ed := cast(*Editor) data;
        doc := active_document(ed);

        return doc != null && key == entry_key(doc.path, false);
    };

    model.expanded = (data: *void, key: u64) -> bool {
        ed := cast(*Editor) data;

        get(ed.expanded_rev);

        for ed.expanded if entry_key(it, true) == key return true;

        return false;
    };

    model.activate = (data: *void, key: u64, on_chevron: bool) {
        ed := cast(*Editor) data;
        entry := find_tree_entry(ed, key);

        if !entry return;

        // The entry is looked at before the tree is listed again by what follows.
        path := copy_string(entry.path,, temp);

        if entry.is_directory toggle_directory(ed, path);
        else open_document(ed, path);
    };

    model.submit = (data: *void, key: u64) {
        ed := cast(*Editor) data;

        if key == ed.entry_key submit_entry_edit(ed);
    };

    // A row that was replaced by another entry's name is not the current one.
    model.cancel = (data: *void, key: u64) {
        ed := cast(*Editor) data;

        if key == ed.entry_key end_entry_edit(ed);
    };

    model.context = (data: *void, key: u64) {
        ed := cast(*Editor) data;
        entry := find_tree_entry(ed, key);

        if !entry return;

        set_target(ed, entry.path, entry.is_directory);
        open_tree_menu(ed);
    };

    return model;
}

// What names a tree row: its path, and whether it is a folder.
entry_key :: (path: string, directory: bool) -> u64 {
    return hash_text(path, ifx directory then cast(u64) 7 else cast(u64) 3);
}

find_tree_entry :: (ed: *Editor, key: u64) -> *Tree_Entry {
    for *ed.tree if entry_key(it.path, it.is_directory) == key return it;

    return null;
}

// The menu of a file or folder in the tree.
open_tree_menu :: (ed: *Editor) {
    entries: [..] Menu_Entry;
    entries.allocator = temp;

    if !ed.target_directory {
        array_add(*entries, .{ label = "Open", icon = .FILE, on_select = handler(ed, (ed: *Editor) {
            open_document(ed, ed.target_path);
        }) });
        array_add(*entries, menu_separator());
    }

    array_add(*entries, .{ label = "New File…", icon = .FILE, on_select = handler(ed, (ed: *Editor) {
        begin_new_entry(ed, false);
    }) });
    array_add(*entries, .{ label = "New Folder…", icon = .FOLDER, on_select = handler(ed, (ed: *Editor) {
        begin_new_entry(ed, true);
    }) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Rename…", on_select = handler(ed, begin_rename) });
    array_add(*entries, .{ label = "Delete", icon = .TRASH, on_select = handler(ed, (ed: *Editor) {
        trash_entry(ed);
    }) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Copy Path", icon = .COPY, on_select = handler(ed, copy_target_path) });
    array_add(*entries, .{ label = "Copy Relative Path", on_select = handler(ed, copy_target_relative_path) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = reveal_label(), icon = .EXTERNAL_LINK, on_select = handler(ed, reveal_target) });
    array_add(*entries, .{ label = "Open in Terminal", on_select = handler(ed, open_terminal_here) });

    context_menu(ed.ui, entries, .{ min_width = 200 });
}

reveal_label :: () -> string {
    #if OS == .MACOS return "Reveal in Finder";
    else #if OS == .WINDOWS return "Reveal in File Explorer";
    else return "Open Containing Folder";
}

// --- Tabs, search and the text ---

// The editor groups, split as `ed.groups` says: a group is its own tabs, search bar, text and language panels.
build_editor_groups :: (ed: *Editor) {
    split_view(*ed.groups, ed, (ed: *Editor, group: int) {
        build_editor_pane(*ed.group_panes[group]);
    });
}

// One group: its tabs floating on the window above a rounded panel that holds the search bar, the text and the language panels.
build_editor_pane :: (pane: *Group_Pane) {
    for column(.{ grow = 1 }) {
        tab_strip(document_tabs_model(pane.ed, pane.group));

        // A tab dropped in the middle of the text joins this group; on an edge it splits the group there.
        body := begin_panel(.EDITOR, .{ grow = 1 });

        body.pointer = true;
        drop_target(body, "tab", drop_handler(pane, (pane: *Group_Pane, payload: *Drag_Payload, info: Drop_Info) {
            doc := find_document(pane.ed, cast(u64) payload.id);

            if doc drop_on_group(pane.ed, doc, (cast(*Group_Pane) payload.data).group, pane.group, drop_zone(info));
        }), mark = .ZONES);

        pane_region(pane);
        end_panel();
    }
}

// One group of the editor: the editor and the part of the split it shows.
Group_Pane :: struct {
    ed: *Editor;
    group: int;
}

// The open documents as `tab_strip` shows them: a tab for each, keyed by its id, which stays right when the list changes.
document_tabs_model :: (ed: *Editor, group: int) -> Tab_Strip_Model {
    model := Tab_Strip_Model.{ data = *ed.group_panes[group], floating = true };

    model.count = (data: *void) -> int {
        pane := cast(*Group_Pane) data;

        get(pane.ed.docs_rev);

        return documents_in(pane.ed, pane.group);
    };

    model.item = (data: *void, index: int) -> Tab_Item {
        pane := cast(*Group_Pane) data;
        doc := nth_in_group(pane.ed, pane.group, index);

        return .{ key = doc.id, label = doc.name, icon = file_icon(doc.name), icon_color = file_tint(doc.name), revision = hash_text(doc.name) };
    };

    model.active = (data: *void, key: u64) -> bool {
        pane := cast(*Group_Pane) data;

        return get(pane.ed.shown[pane.group]) == key;
    };

    model.dirty = (data: *void, key: u64) -> bool {
        pane := cast(*Group_Pane) data;
        doc := find_document(pane.ed, key);

        return doc != null && get(doc.dirty);
    };

    model.select = (data: *void, key: u64) {
        select_document(cast(*Group_Pane) data, key);
    };

    model.close = (data: *void, key: u64) {
        pane := cast(*Group_Pane) data;

        if select_document(pane, key) close_active(pane.ed);
    };

    model.drop = (data: *void, from: *void, key: u64, before: u64) {
        pane := cast(*Group_Pane) data;
        doc := find_document(pane.ed, key);

        if doc drop_document(pane.ed, doc, (cast(*Group_Pane) from).group, pane.group, before);
    };

    model.context = (data: *void, key: u64) {
        pane := cast(*Group_Pane) data;
        doc := find_document(pane.ed, key);

        if !doc return;

        set_target(pane.ed, doc.path, false);
        select_document(pane, key);
        open_tab_menu(pane.ed);
    };

    return model;
}

// The `index`th document of a group, in tab order.
nth_in_group :: (ed: *Editor, group: int, index: int) -> *Document {
    count := 0;

    for ed.docs {
        if !in_group(it, group) continue;

        if count == index return it;

        count += 1;
    }

    return null;
}

// Show the document with this id. Returns whether there is one.
select_document :: (pane: *Group_Pane, id: u64) -> bool {
    for pane.ed.docs {
        if it.id == id {
            show_document(pane.ed, it_index, pane.group);
            return true;
        }
    }

    return false;
}

// The menu of a tab.
open_tab_menu :: (ed: *Editor) {
    entries: [..] Menu_Entry;
    entries.allocator = temp;

    array_add(*entries, .{ label = "Close", icon = .CLOSE, shortcut = letter_shortcut(#char "W", false), on_select = handler(ed, (ed: *Editor) {
        close_active(ed);
    }) });
    array_add(*entries, .{ label = "Move to Next Group", icon = .ARROW_RIGHT, on_select = handler(ed, move_to_other_group) });
    array_add(*entries, .{ label = "Split Right", on_select = handler(ed, split_editor) });
    array_add(*entries, .{ label = "Split Down", on_select = handler(ed, split_editor_down) });
    array_add(*entries, .{ label = "Close Others", enabled = ed.docs.count > 1, on_select = handler(ed, (ed: *Editor) {
        close_others(ed);
    }) });
    array_add(*entries, .{ label = "Close All", on_select = handler(ed, (ed: *Editor) {
        close_all(ed);
    }) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Copy Path", icon = .COPY, enabled = ed.target_path.count > 0, on_select = handler(ed, copy_target_path) });
    array_add(*entries, .{ label = "Copy Relative Path", enabled = ed.target_path.count > 0, on_select = handler(ed, copy_target_relative_path) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = reveal_label(), icon = .EXTERNAL_LINK, enabled = ed.target_path.count > 0, on_select = handler(ed, reveal_target) });

    context_menu(ed.ui, entries, .{ min_width = 190 });
}

// The part of the editor that follows the active document. It is built again when the document
// changes or the line numbers are switched, and not otherwise; everything in it that changes more
// often is a binding.
Pane_Region :: struct {
    ed: *Editor;
    group: int;
    fragment: *Node;
}

pane_region :: (group_pane: *Group_Pane) {
    region := scoped_new(Pane_Region);
    region.ed = group_pane.ed;
    region.group = group_pane.group;
    region.fragment = widget(.FRAGMENT, .GROUP, .{});

    effect(region, (region: *Pane_Region) {
        get(region.ed.pane_keys[region.group]);

        // The effect owns what it builds, and builds without depending on what the widgets read.
        ui := context.ui;
        outer := context.reactive.current;

        context.reactive.current = null;
        array_add(*ui.stack, region.fragment);
        build_pane(region.ed, region.group);
        pop(*ui.stack);
        context.reactive.current = outer;
    });
}

// What the widgets in the pane of one document share.
Pane :: struct {
    ed: *Editor;
    doc: *Document;
    group: int;
    node: *Node; // the text editor
}

// The document a group shows, or null.
group_document :: (ed: *Editor, group: int) -> *Document {
    return find_document(ed, peek(ed.shown[group]));
}

build_pane :: (ed: *Editor, group: int) {
    doc := group_document(ed, group);

    if !doc {
        build_empty_state(ed);
        return;
    }

    pane := scoped_new(Pane);
    pane.ed = ed;
    pane.doc = doc;
    pane.group = group;

    if doc == active_document(ed) && ed.hover_doc != doc clear_hover(ed);
    if doc == active_document(ed) && ed.completion.doc != null && ed.completion.doc != doc end_completion(ed);

    show(pane, (pane: *Pane) -> bool {
        return get(pane.ed.search_open) && get(pane.ed.focus_group) == pane.group;
    }, (pane: *Pane) {
        search_bar(pane.ed);
    });

    options := Editor_Options.{ line_numbers = peek(ed.line_numbers), size = ifx ed.config.font_size > 0 then ed.config.font_size else theme().mono_size + 1, highlight = highlight_jai, highlight_data = doc, tab_width = ed.config.tab_width };

    if Str.ends_with(doc.path, ".jai") options.on_gutter_click = .{ gutter_clicked, pane };

    edit := view_in(doc, group);

    // A view made just now has none of the marks.
    remark(ed, doc);

    node := text_editor(edit, options);

    pane.node = node;

    // The widget reports nothing about the caret, so look after each event it handles.
    watch := scoped_new(Input_Watch);
    watch.inner = node.on_input;
    watch.doc = doc;
    watch.group = group;
    watch.ed = ed;
    node.on_input = .{ watched_input, watch };
    node.all_buttons = true;
    node.wants_hover = true;

    effect(pane, pane_marks);
    effect(pane, popup_guard);

    language_panel(pane);
}

// What the pane shows before a file is open.
build_empty_state :: (ed: *Editor) {
    actions: [5] Empty_Action = .[
        .{ label = "New File", icon = .FILE, on_select = handler(ed, (ed: *Editor) {
            set_target(ed, ed.root, true);
            begin_new_entry(ed, false);
        }) },
        .{ label = "Open File…", icon = .FOLDER_OPEN, shortcut = letter_shortcut(#char "O", false), on_select = handler(ed, (ed: *Editor) {
            request_path(ed, ed.ui, .OPEN);
        }) },
        .{ label = "Open Folder…", icon = .FOLDER, shortcut = letter_shortcut(#char "O", true), on_select = handler(ed, (ed: *Editor) {
            request_path(ed, ed.ui, .FOLDER);
        }) },
        .{ label = "Open Terminal", icon = .TERMINAL, shortcut = "Ctrl+`", on_select = handler(ed, toggle_terminal) },
        .{ label = "Command Palette", icon = .SEARCH, shortcut = letter_shortcut(#char "P", true), on_select = handler(ed, open_palette) }
    ];

    empty_state("No file open", actions, .{ icon = .FILE, focus = true });
}

Input_Watch :: struct {
    inner: Input_Handler;
    doc: *Document;
    group: int;
    ed: *Editor;
}

watched_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    watch := cast(*Input_Watch) data;

    // A press in a group gives it the keyboard.
    if event.kind == .MOUSE_DOWN && (watch.doc != active_document(watch.ed) || watch.group != peek(watch.ed.focus_group)) {
        for watch.ed.docs if it == watch.doc show_document(watch.ed, it_index, watch.group);
    }

    if event.kind == .MOUSE_MOVE && !ui.input.mouse_down && event.button != .RIGHT mouse_moved(watch.ed, watch.doc, node);
    else if event.kind == .MOUSE_DOWN || event.kind == .SCROLL close_mouse_hover(watch.ed);

    // The right button opens the text's menu; the widget never sees it.
    if event.kind == .MOUSE_DOWN && event.button == .RIGHT {
        open_text_menu(watch.ed);
        return;
    }

    if event.button == .RIGHT && (event.kind == .MOUSE_UP || event.kind == .MOUSE_MOVE) return;

    watch.inner.proc(watch.inner.data, ui, node, event);
    sync_doc(watch.doc);

    // Typing a character the server names asks it for a list.
    if event.kind == .TEXT completion_typed(watch.ed, watch.doc, event.character);
}

// The menu of the text: the clipboard, the language features and the formatter.
open_text_menu :: (ed: *Editor) {
    language := ed.language.ready && !ed.language.failed;
    ui := ed.ui;

    entries: [..] Menu_Entry;
    entries.allocator = temp;

    array_add(*entries, .{ label = "Cut", shortcut = letter_shortcut(#char "X", false), on_select = handler(ed, (ed: *Editor) {
        send_key(ed.ui, cast(Key_Code) #char "X", primary_mods());
    }) });
    array_add(*entries, .{ label = "Copy", icon = .COPY, shortcut = letter_shortcut(#char "C", false), on_select = handler(ed, (ed: *Editor) {
        send_key(ed.ui, cast(Key_Code) #char "C", primary_mods());
    }) });
    array_add(*entries, .{ label = "Paste", shortcut = letter_shortcut(#char "V", false), on_select = handler(ed, (ed: *Editor) {
        send_key(ed.ui, cast(Key_Code) #char "V", primary_mods());
    }) });
    array_add(*entries, .{ label = "Select All", shortcut = letter_shortcut(#char "A", false), on_select = handler(ed, (ed: *Editor) {
        send_key(ed.ui, cast(Key_Code) #char "A", primary_mods());
    }) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Go to Definition", icon = .ARROW_RIGHT, shortcut = "F12", enabled = language, on_select = handler(ed, (ed: *Editor) {
        language_request(ed, "textDocument/definition");
    }) });
    array_add(*entries, .{ label = "Show Hover", icon = .INFO, shortcut = "F1", enabled = language, on_select = handler(ed, (ed: *Editor) {
        language_request(ed, "textDocument/hover");
    }) });
    array_add(*entries, .{ label = "Rename Symbol", shortcut = "F2", enabled = language, on_select = handler(ed, begin_symbol_rename) });
    array_add(*entries, .{ label = "Trigger Completion", shortcut = "Ctrl+Space", enabled = language, on_select = handler(ed, (ed: *Editor) {
        completion_request(ed);
    }) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Format Document", icon = .SORT, shortcut = letter_shortcut(#char "F", true), on_select = handler(ed, format_document) });
    array_add(*entries, .{ label = "Find", icon = .SEARCH, shortcut = letter_shortcut(#char "F", false), on_select = handler(ed, (ed: *Editor) {
        set(ed.search_open, true);
    }) });
    array_add(*entries, .{ label = "Command Palette…", shortcut = letter_shortcut(#char "P", true), on_select = handler(ed, open_palette) });

    context_menu(ui, entries, .{ min_width = 210 });
}

// The marks over the text: search matches and diagnostics. It finds the matches again when the
// text, the query or the mode changes.
pane_marks :: (pane: *Pane) {
    ed := pane.ed;
    doc := pane.doc;

    get(doc.version);
    get(doc.diagnostics_rev);
    get(ed.query_rev);
    get(ed.search_regex);

    // The search belongs to the group that has the keyboard; the other one shows only diagnostics.
    focused := get(ed.focus_group) == pane.group;

    if focused {
        if get(ed.search_open) {
            update_search(ed, doc);
        } else {
            array_reset(*ed.search_marks);
            ed.search_current = -1;
        }
    }

    marks: [..] Text_Mark;
    marks.allocator = temp;
    if focused for ed.search_marks array_add(*marks, it);
    for doc.diagnostic_marks array_add(*marks, it);

    set_marks(view_in(doc, pane.group), marks);
    if focused bump(ed.search_rev);
}

// A hover belongs to one text and caret; drop it when they change. The completion list follows the text as it is typed.
popup_guard :: (pane: *Pane) {
    ed := pane.ed;
    doc := pane.doc;

    get(doc.version);
    get(doc.caret);

    if ed.hover_doc && (ed.hover_doc != doc || ed.hover_version != doc.edit.buffer.version || ed.hover_cursor != view(doc).cursor) clear_hover(ed);
}

// The search bar: a query field, regex toggle, next and previous, and the match count.
search_bar :: (ed: *Editor) {
    t := theme();

    for row(.{ padding_x = 10, padding_y = 5, gap = 6, align = .CENTER, background = t.surface }) {
        icon(.SEARCH, .{ size = t.icon_size, muted = true });

        text_field(*ed.search_query, .{ placeholder = "Find (text or regex)", grow = 1, on_change = handler(ed, (ed: *Editor) {
            bump(ed.query_rev);
        }), on_submit = handler(ed, search_next) });

        checkbox(ed.search_regex, "Regex");

        summary := label(ed, (ed: *Editor) -> string {
            get(ed.search_rev);

            if ed.search_error.count return ed.search_error;

            return tprint("% matches", ed.search_marks.count);
        }, .{ muted = true, size = small_size() });

        bind(summary, ed, (ed: *Editor, node: *Node) {
            get(ed.search_rev);

            style := node.text_style;
            style.color = ifx ed.search_error.count then theme().error else theme().text_muted;
            set_text_style(node, style);
        });

        button("", .{ variant = .SUBTLE, icon = .ARROW_UP, tooltip = "Previous Match", on_click = handler(ed, search_previous) });
        button("", .{ variant = .SUBTLE, icon = .ARROW_DOWN, tooltip = "Next Match", on_click = handler(ed, search_next) });
        button("", .{ variant = .SUBTLE, icon = .CLOSE, tooltip = "Close (Escape)", on_click = handler(ed, (ed: *Editor) {
            set(ed.search_open, false);
        }) });
    }
}

search_next :: (ed: *Editor) {
    doc := active_document(ed);
    if doc step_match(ed, doc, 1);
}

search_previous :: (ed: *Editor) {
    doc := active_document(ed);
    if doc step_match(ed, doc, -1);
}

// --- Problems ---

// One diagnostic in the problems pane. The message and the file's name are the pane's own copies.
Problem :: struct {
    doc_id: u64;
    line: int;
    character: int;
    severity: int; // 1 error, 2 warning, 3 information, 4 hint
    message: string;
    file: string;
}

// The diagnostics of every open document, as a list again each time one changes.
problem_count :: (ed: *Editor) -> int {
    get(ed.docs_rev);

    for ed.problems {
        free(it.message.data);
        free(it.file.data);
    }

    array_reset(*ed.problems);

    for doc: ed.docs {
        get(doc.diagnostics_rev);

        for *diagnostic: doc.diagnostics.items {
            pos := Lsp.read_position(Lsp.get(Lsp.get(diagnostic, "range"), "start"));
            severity := cast(int) Lsp.number(Lsp.get(diagnostic, "severity"));

            array_add(*ed.problems, .{ doc_id = doc.id, line = pos.line, character = pos.character, severity = ifx severity == 0 then 1 else severity, message = copy_string(Lsp.text(Lsp.get(diagnostic, "message"))), file = copy_string(doc.name) });
        }
    }

    return ed.problems.count;
}

// How many diagnostics the open documents have.
problem_total :: (ed: *Editor) -> int {
    get(ed.docs_rev);

    count := 0;

    for doc: ed.docs {
        get(doc.diagnostics_rev);
        count += doc.diagnostics.items.count;
    }

    return count;
}

problem_key :: (ed: *Editor, index: int) -> u64 {
    problem := ed.problems[index];

    return hash_text(problem.message, hash_text(problem.file, cast(u64) (problem.line * 4096 + problem.character) + 1));
}

// A problem row keeps where it points, so a click needs nothing from the list.
Problem_Row :: struct {
    ed: *Editor;
    doc_id: u64;
    line: int;
    character: int;
}

problem_row :: (ed: *Editor, item: *Each_Item) {
    problem := ed.problems[peek(item.index)];

    row := scoped_new(Problem_Row);
    row.ed = ed;
    row.doc_id = problem.doc_id;
    row.line = problem.line;
    row.character = problem.character;

    t := theme();
    kind := Icon.ERROR;
    color := t.error;

    if problem.severity == 2 {
        kind = .WARNING;
        color = t.warning;
    } else if problem.severity > 2 {
        kind = .INFO;
        color = t.accent;
    }

    list_item(tprint("%   %:%:%", problem.message, problem.file, problem.line + 1, problem.character + 1), .{ icon = kind, icon_color = color, on_click = handler(row, (row: *Problem_Row) {
        doc := find_document(row.ed, row.doc_id);
        if !doc return;

        for row.ed.docs if it == doc show_document(row.ed, it_index);

        at := Lsp.byte_offset(contents(view(doc)), .{ line = row.line, character = row.character });

        select_range(doc, at, at);
    }) });
}

build_problems_pane :: (ed: *Editor) {
    for column(.{ grow = 1 }) {
        for row(.{ gap = 6, padding_x = 10, padding_y = 4, align = .CENTER }) {
            label(ed, (ed: *Editor) -> string {
                count := problem_total(ed);

                if count == 0 return "No problems";
                if count == 1 return "1 problem";

                return tprint("% problems", count);
            }, .{ muted = true, size = small_size() });
        }

        for scroll(.{ grow = 1 }) {
            each(ed, problem_count, problem_key, problem_row);
        }
    }
}

// --- Status bar ---

// The bar along the bottom: the last message on the left; the caret, the language and the settings on the right.
build_status_bar :: (ed: *Editor) {
    t := theme();

    for row(.{ height = 24, gap = 10, padding_x = 10, align = .CENTER, background = t.background }) {
        dot := widget(.LEAF, .CUSTOM, .{ width = 8, height = 8 });

        dot.paint_data = ed;
        dot.paint = (ui: *UI_State, node: *Node) {
            ed := cast(*Editor) node.paint_data;

            get(ed.tick);
            get(ed.popup_rev);

            t := theme();
            color := t.text_muted;

            if ed.language.ready && !ed.language.failed color = t.success;
            else if ed.language.failed color = t.error;

            draw_circle(ui, .{ node.rect.x + 4, node.rect.y + 4 }, 4, color);
        };

        label(ed, (ed: *Editor) -> string {
            return get(ed.status);
        }, .{ size = small_size(), secondary = true });

        spacer();

        if ed.config_problem.count build_settings_warning(ed);

        build_problem_counts(ed);
        build_terminal_toggle(ed);

        modified := label(ed, (ed: *Editor) -> string {
            doc := active_document(ed);
            return ifx doc != null && get(doc.dirty) then "modified" else "";
        }, .{ size = small_size() });

        bind(modified, ed, (ed: *Editor, node: *Node) {
            style := node.text_style;
            style.color = theme().warning;
            set_text_style(node, style);
        });

        label(ed, (ed: *Editor) -> string {
            doc := active_document(ed);
            if !doc return "";

            caret := get(doc.caret);
            return tprint("Ln %, Col %", caret.line + 1, caret.column + 1);
        }, .{ size = small_size(), secondary = true });

        label(ed, (ed: *Editor) -> string {
            if !active_document(ed) return "";

            return tprint("Spaces: %", ed.config.tab_width);
        }, .{ size = small_size(), secondary = true });

        label(ed, (ed: *Editor) -> string {
            doc := active_document(ed);
            if !doc return "";

            return language_name(doc.name);
        }, .{ size = small_size(), weight = .SEMIBOLD, accent = true });
    }
}

// Says in the status bar that the settings file did not load; a click opens it and shows what is wrong with it.
build_settings_warning :: (ed: *Editor) {
    t := theme();
    item := begin_container(.HORIZONTAL, .BUTTON, .{ gap = 4, align = .CENTER, padding_x = 4, radius = t.radius_small });

    item.pointer = true;
    item.animated = true;
    item.on_click = handler(ed, (ed: *Editor) {
        open_document(ed, absolute_path(ed.config_file));
        set_status(ed, tprint("Settings not saved: %. Fix the file and restart the editor.", ed.config_problem));
    });
    tooltip(item, ed.config_problem);

    set_label(item, "Settings not saved");
    icon(.WARNING, .{ size = t.icon_size, color = t.warning });
    label("Settings not saved", .{ size = small_size() });
    end_container(context.ui);
}

// The count of errors and warnings in the status bar; a click opens the problems pane.
build_problem_counts :: (ed: *Editor) {
    t := theme();
    item := begin_container(.HORIZONTAL, .BUTTON, .{ gap = 4, align = .CENTER, padding_x = 4, radius = t.radius_small });

    item.pointer = true;
    item.animated = true;
    item.on_click = handler(ed, (ed: *Editor) {
        show_panel(ed, "problems");
    });

    set_label(item, "Problems");

    icon(.ERROR, .{ size = t.icon_size, color = t.error });
    errors_label := label(ed, (ed: *Editor) -> string {
        errors, _ := problem_severities(ed);
        return tprint("%", errors);
    }, .{ size = small_size(), weight = .SEMIBOLD });

    bind(errors_label, ed, (ed: *Editor, node: *Node) {
        errors, _ := problem_severities(ed);
        style := node.text_style;
        style.color = ifx errors > 0 then theme().error else theme().text_secondary;
        set_text_style(node, style);
    });

    icon(.WARNING, .{ size = t.icon_size, color = t.warning });
    warnings_label := label(ed, (ed: *Editor) -> string {
        _, warnings := problem_severities(ed);
        return tprint("%", warnings);
    }, .{ size = small_size(), weight = .SEMIBOLD });

    bind(warnings_label, ed, (ed: *Editor, node: *Node) {
        _, warnings := problem_severities(ed);
        style := node.text_style;
        style.color = ifx warnings > 0 then theme().warning else theme().text_secondary;
        set_text_style(node, style);
    });

    end_container(context.ui);
}

// The status bar's terminal button: it shows or hides the terminal.
build_terminal_toggle :: (ed: *Editor) {
    t := theme();
    item := begin_container(.HORIZONTAL, .BUTTON, .{ gap = 4, align = .CENTER, padding_x = 4, radius = t.radius_small });

    item.pointer = true;
    item.animated = true;
    item.on_click = handler(ed, toggle_terminal);
    tooltip(item, "Terminal (Ctrl+`)");

    set_label(item, "Terminal");
    icon(.TERMINAL, .{ size = t.icon_size, muted = true });
    end_container(context.ui);
}

// How many errors and warnings the open documents have.
problem_severities :: (ed: *Editor) -> errors: int, warnings: int {
    get(ed.docs_rev);

    errors := 0;
    warnings := 0;

    for doc: ed.docs {
        get(doc.diagnostics_rev);

        for *diagnostic: doc.diagnostics.items {
            severity := cast(int) Lsp.number(Lsp.get(diagnostic, "severity"));

            if severity == 2 warnings += 1;
            else if severity <= 1 errors += 1;
        }
    }

    return errors, warnings;
}

// The name of the language of a file, by its extension.
language_name :: (name: string) -> string {
    if Str.ends_with(name, ".jai") return "Jai";
    if Str.ends_with(name, ".md") return "Markdown";
    if Str.ends_with(name, ".json") return "JSON";
    if Str.ends_with(name, ".toml") return "TOML";
    if Str.ends_with(name, ".rs") return "Rust";

    return "Plain Text";
}
