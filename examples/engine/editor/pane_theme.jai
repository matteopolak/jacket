// The theme editor: every colour, size and spacing of the UI theme as a widget, applied live to
// every window; the bundled themes and presets; and saving and loading the theme as JSON.

// Remembers what the theme pane should say (an owned copy of `text`).
set_theme_status :: (ed: *Editor, text: string) {
    Basic.free(ed.theme_status.data);
    ed.theme_status = copy_string(text);
}

// Applies the editor's working theme to the UI (and every window it has).
apply_theme :: (ed: *Editor) {
    if ed.ui set_theme(ed.ui, ed.theme);
}

// The fields of `Theme`: its colours get colour pickers, as every `Color` does.
editor_theme_fields :: () -> [..] Field {
    return struct_fields(type_info(Theme),, temp);
}

// Replaces the whole theme (a preset or a loaded file) as one undoable edit.
set_theme_value :: (ed: *Editor, value: Theme, label_text: string) -> bool {
    field := Field.{ name = "theme", label = "theme", kind = .HEADER, offset = 0, size = size_of(Theme) };
    v := value;

    return set_field_bytes(ed, raw_target(*ed.theme, label_text), field, bytes_of(*v));
}

// Switches to one of the built-in themes.
theme_preset :: (ed: *Editor, mode: Theme_Mode) {
    forget_saved_theme(ed);
    set_theme_value(ed, editor_theme(mode), "Theme preset");
}

// Switches to a bundled theme: its colours, with the sizes of the current theme, and remembers it in the preferences.
// Returns false for an unknown id.
theme_bundled :: (ed: *Editor, id: string) -> bool {
    theme, found := bundled_theme(id, ed.theme);

    if !found return false;

    for bundled_themes() if it.id == id ed.preferences.theme = it.id;

    editor_save_preferences(ed);

    return set_theme_value(ed, theme, "Theme");
}

// Forgets the saved bundled theme: the theme is now a preset or a file, which the preferences do not keep.
forget_saved_theme :: (ed: *Editor) {
    if !ed.preferences.theme.count return;

    ed.preferences.theme = "";
    editor_save_preferences(ed);
}

// Writes the theme as JSON to a file. Returns false if the file cannot be written.
theme_save :: (ed: *Editor, path: string) -> bool {
    text := theme_to_json(ed.theme);

    defer Basic.free(text.data);

    ok := write_entire_file(path, text);

    set_theme_status(ed, ifx ok then tprint("Saved %", path) else tprint("Could not write %", path));

    return ok;
}

// Loads a theme written by `theme_save` and applies it. Returns an error message, empty on success.
theme_load :: (ed: *Editor, path: string) -> string {
    text, ok := read_entire_file(path);
    if !ok {
        set_theme_status(ed, tprint("Could not read %", path));
        return ed.theme_status;
    }

    defer Basic.free(text.data);

    loaded, error := theme_from_json(text, ed.theme);

    if error.count {
        set_theme_status(ed, error);
        return error;
    }

    forget_saved_theme(ed);
    set_theme_value(ed, loaded, "Load theme");
    set_theme_status(ed, tprint("Loaded %", path));

    return "";
}

Preset_Pick :: struct {
    ed: *Editor;
    mode: Theme_Mode;
}

Theme_Pick :: struct {
    ed: *Editor;
    id: string;
}

// How many theme buttons share a row of the pane.
THEMES_PER_ROW :: 3;

// The bundled themes as rows of buttons.
theme_buttons :: (ed: *Editor) {
    themes := bundled_themes();
    rows := (themes.count + THEMES_PER_ROW - 1) / THEMES_PER_ROW;

    for line: 0..rows - 1 {
        for row(.{ gap = 4 }) {
            for column: 0..THEMES_PER_ROW - 1 {
                at := line * THEMES_PER_ROW + column;

                if at >= themes.count continue;

                pick := scoped_new(Theme_Pick);
                pick.ed = ed;
                pick.id = themes[at].id;
                button(themes[at].name, .{ grow = 1, on_click = handler(pick, (pick: *Theme_Pick) {
                    theme_bundled(pick.ed, pick.id);
                }) });
            }
        }
    }
}

// Builds the theme pane.
build_theme_pane :: (ed: *Editor) {
    t := theme();

    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            for section_card() {
                section_header("Theme", .MATERIAL, t.text_muted);

                for section_body() {
                    theme_buttons(ed);

                    for row(.{ gap = 4 }) {
                        names := string.["Midnight", "Contrast"];
                        modes := Theme_Mode.[.MIDNIGHT, .HIGH_CONTRAST];

                        for 0..1 {
                            pick := scoped_new(Preset_Pick);
                            pick.ed = ed;
                            pick.mode = modes[it];
                            button(names[it], .{ grow = 1, on_click = handler(pick, (pick: *Preset_Pick) {
                                theme_preset(pick.ed, pick.mode);
                            }) });
                        }
                    }
                }
            }

            for section_card() {
                section_header("File", .FILE, t.text_muted);

                for section_body() {
                    for row(.{ gap = 4, align = .CENTER }) {
                        text_field(*ed.theme_path, .{ placeholder = "theme.json", grow = 1 });
                        button("Save", .{ icon = .SAVE, on_click = handler(ed, (ed: *Editor) {
                            theme_save(ed, contents(*ed.theme_path));
                        }) });
                        button("Load", .{ icon = .FOLDER_OPEN, on_click = handler(ed, (ed: *Editor) {
                            theme_load(ed, contents(*ed.theme_path));
                        }) });
                    }
                }
            }

            settings_section(ed, "Colours and Sizes", .GEAR, t.text_muted, raw_target(*ed.theme, "Theme"), editor_theme_fields());
        }
    }
}
