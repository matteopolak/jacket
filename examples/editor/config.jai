// The editor's settings, kept as JSON next to the user's other dotfiles. `JAI_EDITOR_CONFIG`
// names another file. A missing or invalid file gives the defaults; the file is written when the
// editor closes, so a hand edit survives only if made while the editor is not running.

// The documents one editor group had open: paths relative to the folder the editor was on (a path outside it is absolute), in tab order.
Group_Files :: struct @json(default) {
    group: int; // the group's number in `Config.groups`
    files: [] string;
    active: string; // the file the group showed; empty for none
}

Config :: struct @json(default) {
    font_size: float; // points; 0 is the theme's code size
    theme: string = DEFAULT_THEME_ID; // the id of a bundled theme; "dark" and "light" from earlier versions still work
    tab_width: int = 4;
    line_numbers: bool = true;
    layout: string; // the dock's panes, as the dock saves them
    groups: string; // how the editor groups are split, as `split_tree_save` writes it; empty for one group
    group_files: [] Group_Files; // the open documents of each group, reopened on start when `files_root` is the folder being opened
    files_root: string; // the folder `group_files` belongs to
    last_root: string;
    ui_zoom: float = 1; // how big the interface is: 1 is the normal size, see `set_zoom`
}

config_path :: () -> string {
    override := environment_variable("JAI_EDITOR_CONFIG");
    if override.count return override;

    home := environment_variable("HOME");
    if !home.count home = environment_variable("USERPROFILE");
    if !home.count return "";

    return tprint("%/.jai-editor.json", home);
}

// Read the configuration from `path`; the defaults when it cannot be read or parsed.
load_config :: (path: string) -> Config {
    if !path.count || !file_exists(path) return .{};

    text, ok := read_entire_file(path);
    if !ok return .{};

    defer free(text.data);

    config, error := from_json(Config, text);

    if error.kind != .NONE {
        return .{};
    }

    return config;
}

// Write the configuration to `path` as pretty JSON.
save_config :: (config: Config, path: string) -> bool {
    if !path.count return false;

    text := to_json(config, pretty = true);
    defer free(text.data);

    return write_entire_file(path, text);
}
