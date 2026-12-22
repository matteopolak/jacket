// The editor's settings, kept as JSON next to the user's other dotfiles. `JAI_EDITOR_CONFIG`
// names another file. A missing file gives the defaults. A file that cannot be read or parsed also
// gives them, and is never written over: the editor says what is wrong with it and saves nothing
// until it has loaded. The file is written when the editor closes, so a hand edit survives only if
// made while the editor is not running.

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

// Read the configuration from `path`; the defaults when there is no file there. A file that cannot be read or parsed
// gives the defaults too, with `problem`, in temporary storage, saying what is wrong with it.
load_config :: (path: string) -> config: Config, problem: string {
    if !path.count return .{}, "";

    text, failure := Fs.read_text(path);

    if failure.error == .NOT_FOUND return .{}, "";
    if Fs.failed(failure) return .{}, Fs.describe(failure);

    defer free(text);

    config, error := from_json(Config, text);

    if error.kind != .NONE return .{}, tprint("%: %", path, error_text(error));

    return config, "";
}

// Write the configuration to `path` as pretty JSON, replacing the file in one step, so a write that fails leaves the old
// one. A file that is there and cannot be loaded is left as it is. Returns what kept the file from being written, in
// temporary storage; empty when it was, or when there is no `path` to write.
save_config :: (config: Config, path: string) -> problem: string {
    if !path.count return "";

    _, unreadable := load_config(path,, temp);

    if unreadable.count return unreadable;

    text := to_json(config, pretty = true);

    defer free(text.data);

    failure := Fs.write_text(link_target(path), text);

    if Fs.failed(failure) return Fs.describe(failure);

    return "";
}

#scope_file

// Where a write to `path` has to go: what the symbolic links at `path` lead to, so that replacing the file keeps them.
link_target :: (path: string) -> string {
    target := path;

    // A chain longer than this is a loop, which `load_config` has already refused.
    for 1..16 {
        next, failure := Fs.read_link(target,, temp);

        if Fs.failed(failure) break;

        target = ifx Fs.is_absolute(next) then next else Fs.join(Fs.parent(target), next,, temp);
    }

    return target;
}
