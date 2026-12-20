// The editor's colour theme: the one in the settings, a picker on the command palette that previews each
// theme as the highlight moves, and the same choice for a picture taken without a settings file.

// The most themes the picker lists.
MAX_THEMES :: 32;

// What a line of the theme picker runs.
Theme_Pick :: struct {
    ed: *Editor;
    id: string;
}

// The id of a bundled theme from a settings value; the earlier settings wrote "dark" and "light".
theme_id_of :: (setting: string) -> string {
    if setting == "dark" return "jacket-dark";
    if setting == "light" return "jacket-light";

    return setting;
}

// The theme a settings value names: the default for one that names no bundled theme.
saved_theme :: (setting: string) -> Theme {
    theme, found := bundled_theme(theme_id_of(setting));

    if !found theme, _ = bundled_theme(DEFAULT_THEME_ID);

    return theme;
}

// Use the bundled theme `id` now, and keep it in the settings. Returns false for an id no theme has.
choose_theme :: (ed: *Editor, id: string) -> bool {
    theme, found := bundled_theme(id);

    if !found return false;

    set_theme(ed.ui, theme);

    old := ed.config.theme;

    // A setting that is the default is not owned; an equal text read from the file is, but costs a few bytes at most.
    ed.config.theme = ifx id == DEFAULT_THEME_ID then DEFAULT_THEME_ID else copy_string(id);
    if old != DEFAULT_THEME_ID free(old.data);

    if ed.config_file.count {
        last := ed.config.last_root;
        ed.config.last_root = ed.root;
        save_config(ed.config, ed.config_file);
        ed.config.last_root = last;
    }

    return true;
}

// Put the saved theme back, after a preview.
restore_theme :: (ed: *Editor) {
    set_theme(ed.ui, saved_theme(ed.config.theme));
}

// Open the theme picker: the bundled themes in a palette, the saved one highlighted. Moving through the list shows each
// theme; Enter keeps one, and Escape puts the saved one back.
open_theme_picker :: (ed: *Editor) {
    themes := bundled_themes();
    current := theme_id_of(ed.config.theme);
    commands: [..] Palette_Command;
    commands.allocator = temp;
    selected := 0;

    for themes {
        if it_index >= MAX_THEMES break;

        pick := *ed.theme_picks[it_index];

        pick.ed = ed;
        pick.id = it.id;

        if it.id == current selected = it_index;

        array_add(*commands, .{ label = it.name, icon = .GEAR, on_preview = handler(pick, (pick: *Theme_Pick) {
            theme, _ := bundled_theme(pick.id);
            set_theme(pick.ed.ui, theme);
        }), on_run = handler(pick, (pick: *Theme_Pick) {
            choose_theme(pick.ed, pick.id);
        }) });
    }

    command_palette(ed.ui, commands, .{ placeholder = "Color theme", lines = commands.count, selected = selected, on_close = handler(ed, restore_theme) });
}
