// The editor's own preferences: how big it draws and how fast, in front and behind other apps. They
// are saved beside the layout and edited in the Preferences pane.

// How the editor paces its frames. The defaults draw no faster than the display and slow to a
// trickle while another app has focus, so an idle editor costs little.
Editor_Preferences :: struct {
    ui_zoom: float = 1; @range(0.25,4) // how big the interface is on top of the theme's sizes
    vsync := true; // wait for the display before showing a frame
    frame_rate_limit: s32 = 0; @range(0,360) // frames a second at most; 0: no limit beyond vsync
    theme: string; // the id of the bundled theme chosen in the theme pane; empty for the default look
    background_frame_rate: s32 = 10; @range(1,120) // frames a second while another app has focus
}

// The shortcut texts menus and the palette show: Cmd on macOS, Ctrl elsewhere.
#if OS == .MACOS {
    ZOOM_IN_TEXT :: "Cmd+=";
    ZOOM_OUT_TEXT :: "Cmd+-";
    ZOOM_RESET_TEXT :: "Cmd+0";
} else {
    ZOOM_IN_TEXT :: "Ctrl+=";
    ZOOM_OUT_TEXT :: "Ctrl+-";
    ZOOM_RESET_TEXT :: "Ctrl+0";
}

// The sizes Zoom In and Zoom Out step through.
ZOOM_STEPS :: float.[0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

// The next zoom after `zoom` in the given direction: the nearest step above (`in`) or below it.
// At the largest or smallest step it stays there.
//
// ```jai
// assert(stepped_zoom(1.0, true) == 1.1);
// assert(stepped_zoom(1.0, false) == 0.9);
// assert(stepped_zoom(2.0, true) == 2.0);
// ```
stepped_zoom :: (zoom: float, bigger: bool) -> float {
    if bigger {
        for ZOOM_STEPS if it > zoom + ZOOM_EPSILON return it;
        return ZOOM_STEPS[ZOOM_STEPS.count - 1];
    }

    for < ZOOM_STEPS if it < zoom - ZOOM_EPSILON return it;

    return ZOOM_STEPS[0];
}

// Sets the zoom, puts it into effect and saves it with the other preferences.
editor_set_zoom :: (ed: *Editor, zoom: float) {
    ed.preferences.ui_zoom = clamp(zoom, MIN_ZOOM, MAX_ZOOM);
    apply_preferences(ed);
    editor_save_preferences(ed);
}

// Makes the interface one step bigger or smaller.
editor_zoom_step :: (ed: *Editor, bigger: bool) {
    editor_set_zoom(ed, stepped_zoom(ed.preferences.ui_zoom, bigger));
}

// Zoom In, Zoom Out and Actual Size (zoom 1).
editor_zoom_in :: (ed: *Editor) {
    editor_zoom_step(ed, true);
}

editor_zoom_out :: (ed: *Editor) {
    editor_zoom_step(ed, false);
}

editor_zoom_reset :: (ed: *Editor) {
    editor_set_zoom(ed, 1);
}

// The zoom shortcuts: the primary key (Cmd on macOS, Ctrl elsewhere) with `+` or `=`, `-` or `0`.
// Returns whether the key was one.
zoom_shortcut :: (ed: *Editor, key: Key_Code, mods: Modifiers) -> bool {
    if !primary_held(mods) || mods.alt return false;

    if key == {
        case cast(Key_Code) #char "="; #through;
        case cast(Key_Code) #char "+"; editor_zoom_in(ed);
        case cast(Key_Code) #char "-"; #through;
        case cast(Key_Code) #char "_"; editor_zoom_out(ed);
        case cast(Key_Code) #char "0"; editor_zoom_reset(ed);
        case; return false;
    }

    return true;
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

// Loads the preferences saved by `editor_save_preferences`. A field the file lacks keeps its default
// and a field the editor does not know is ignored, so a file from another version or written by hand
// still loads. A file that is not valid JSON, or has a field of the wrong type, is reported in the
// log and the current preferences stay. Returns that message, or "" when there is no file or it loaded.
//
// ```jai,no_run
// // editor_preferences.json holds {"ui_zoom": 2}
// assert(editor_load_preferences(ed) == "");
// assert(ed.preferences.ui_zoom == 2 && ed.preferences.vsync);
// ```
editor_load_preferences :: (ed: *Editor) -> string {
    text, ok := read_entire_file(ed.config.preferences_path);
    if !ok return "";

    defer Basic.free(text.data);

    prefs, error := Preferences_Json.from_json(Editor_Preferences, text, .{ missing_fields_default = true });

    if error.kind != .NONE {
        message := tprint("%:%:%: %", ed.config.preferences_path, error.line, error.column, error.message);
        log("preferences: %", message, level = .WARNING);
        return message;
    }

    // The theme is kept as the id the library lists, so the preferences own no text; an id it does not know is dropped.
    saved := prefs.theme;
    prefs.theme = "";

    for bundled_themes() if it.id == saved prefs.theme = it.id;

    Basic.free(saved.data);
    ed.preferences = prefs;

    return "";
}

// Puts the theme the preferences name into effect, as the starting theme (no undo step). Returns false when none is named.
apply_saved_theme :: (ed: *Editor) -> bool {
    if !ed.preferences.theme.count return false;

    theme, found := bundled_theme(ed.preferences.theme, ed.theme);

    if !found return false;

    ed.theme = theme;
    apply_theme(ed);

    return true;
}

// Writes the preferences beside the layout.
editor_save_preferences :: (ed: *Editor) -> bool {
    text := Preferences_Json.to_json(ed.preferences, pretty = true);
    defer Basic.free(text.data);

    return write_entire_file(ed.config.preferences_path, text);
}

// Puts the preferences into effect: the zoom and vsync on every window. The frame rates take effect at the next frame.
apply_preferences :: (ed: *Editor) {
    if !ed.ui return;

    set_zoom(ed.ui, ed.preferences.ui_zoom);
    set_vsync(ed.ui, ed.preferences.vsync);
}

// Builds the preferences pane.
build_preferences_pane :: (ed: *Editor) {
    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            all := struct_fields(type_info(Editor_Preferences),, temp);
            target := raw_target(*ed.preferences, "Preferences");

            settings_section(ed, "Interface", .GEAR, theme().text_muted, target, pick_fields(all, "ui_zoom=zoom"));
            settings_section(ed, "Performance", .GEAR, theme().text_muted, target, pick_fields(all,
                "vsync=VSync", "frame_rate_limit", "background_frame_rate=in_background"));
        }
    }
}

#scope_file

Preferences_Json :: #import "Extensions/Json";

// How often the editor looks for work when vsync paces it: above any common display rate.
VSYNC_POLL_RATE :: 240;

// Zoom steps closer than this are the same step.
ZOOM_EPSILON :: 0.001;
