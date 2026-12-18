// The editor's own preferences: how fast it draws, in front and behind other apps. They are saved
// beside the layout and edited in the Preferences pane.

// How the editor paces its frames. The defaults draw no faster than the display and slow to a
// trickle while another app has focus, so an idle editor costs little.
Editor_Preferences :: struct {
    vsync := true; // wait for the display before showing a frame
    frame_rate_limit: s32 = 0; @range(0,360) // frames a second at most; 0: no limit beyond vsync
    background_frame_rate: s32 = 10; @range(1,120) // frames a second while another app has focus
}

// Seconds between the editor's frames: the limit for whether the editor has focus. With no limit
// and vsync on, the display paces frames and this only caps how often the editor looks for work.
frame_interval :: (prefs: Editor_Preferences, focused: bool) -> float {
    rate := prefs.frame_rate_limit;

    if !focused {
        rate = ifx rate > 0 then min(rate, prefs.background_frame_rate) else prefs.background_frame_rate;
    }

    if rate > 0 return 1.0 / rate;
    if prefs.vsync return 1.0 / VSYNC_POLL_RATE;

    return 0;
}

// Loads the preferences saved by `editor_save_preferences`, keeping the defaults when there are none.
editor_load_preferences :: (ed: *Editor) {
    text, ok := read_entire_file(ed.config.preferences_path);
    if !ok return;

    defer Basic.free(text.data);

    prefs, error := Preferences_Json.from_json(Editor_Preferences, text);
    if error.kind == .NONE ed.preferences = prefs;
}

// Writes the preferences beside the layout.
editor_save_preferences :: (ed: *Editor) -> bool {
    text := Preferences_Json.to_json(ed.preferences, pretty = true);
    defer Basic.free(text.data);

    return write_entire_file(ed.config.preferences_path, text);
}

// Puts the preferences into effect: vsync on every window. The frame rates take effect at the next frame.
apply_preferences :: (ed: *Editor) {
    if ed.ui set_vsync(ed.ui, ed.preferences.vsync);
}

// Builds the preferences pane.
build_preferences_pane :: (ed: *Editor) {
    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            all := struct_fields(type_info(Editor_Preferences),, temp);
            target := raw_target(*ed.preferences, "Preferences");

            settings_section(ed, "Performance", .GEAR, theme().text_muted, target, pick_fields(all,
                "vsync=VSync", "frame_rate_limit", "background_frame_rate=in_background"));
        }
    }
}

#scope_file

Preferences_Json :: #import "Extensions/Json";

// How often the editor looks for work when vsync paces it: above any common display rate.
VSYNC_POLL_RATE :: 240;
