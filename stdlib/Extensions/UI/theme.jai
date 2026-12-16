// Colours, sizes and spacing widgets take unless a style says otherwise.

// Light or dark defaults for `default_theme`.
//
// ```jai
// #import "Math";
// light := default_theme(.LIGHT);
// dark := default_theme(.DARK);
// assert(light.background != dark.background);
// ```
Theme_Mode :: enum u8 {
    DARK;
    LIGHT;
}

// The look of the library's widgets. Change fields on `ui.theme` (or `set_theme`) to restyle everything.
//
// ```jai
// t := default_theme();
// t.accent = hex(0xFF5500);
// ```
Theme :: struct {
    background: Color; // the window
    surface: Color; // panels and bars
    surface_raised: Color; // controls: buttons, fields
    surface_hover: Color;
    surface_pressed: Color;
    text: Color;
    text_muted: Color;
    accent: Color;
    accent_text: Color; // text on the accent colour
    outline: Color;
    selection: Color;
    caret: Color;
    error: Color;
    warning: Color;
    font_size: float = 14;
    mono_size: float = 13;
    radius: float = 5;
    padding: float = 8; // inside a control
    gap: float = 8; // between controls
}

// The built-in theme for `mode`.
//
// - mode: dark or light colours.
//
// ```jai
// #import "Math";
// ui := headless(.{ theme = .LIGHT });
// defer free(*ui);
// push_ui(*ui);
// assert(theme().background == default_theme(.LIGHT).background);
// pop_ui();
// ```
default_theme :: (mode: Theme_Mode = .DARK) -> Theme {
    theme: Theme;

    if mode == .DARK {
        theme.background = hex(0x1E1F22);
        theme.surface = hex(0x25262A);
        theme.surface_raised = hex(0x303236);
        theme.surface_hover = hex(0x3A3D42);
        theme.surface_pressed = hex(0x2A2C30);
        theme.text = hex(0xDCDDE0);
        theme.text_muted = hex(0x8B8E94);
        theme.accent = hex(0x4C7DF0);
        theme.accent_text = hex(0xFFFFFF);
        theme.outline = hex(0x3F4247);
        theme.selection = hex(0x4C7DF0, 0.38);
        theme.caret = hex(0xF2F3F5);
        theme.error = hex(0xF0605D);
        theme.warning = hex(0xE5B94A);
    } else {
        theme.background = hex(0xF6F6F7);
        theme.surface = hex(0xEBEBED);
        theme.surface_raised = hex(0xFFFFFF);
        theme.surface_hover = hex(0xE2E3E6);
        theme.surface_pressed = hex(0xD5D7DB);
        theme.text = hex(0x1D1E20);
        theme.text_muted = hex(0x6B6E75);
        theme.accent = hex(0x2F62E0);
        theme.accent_text = hex(0xFFFFFF);
        theme.outline = hex(0xC9CBD0);
        theme.selection = hex(0x2F62E0, 0.28);
        theme.caret = hex(0x1D1E20);
        theme.error = hex(0xD6403D);
        theme.warning = hex(0xB5851A);
    }

    return theme;
}

// Replace the theme of the UI being built. Every binding and paint procedure that read the theme
// runs again, and nothing else does.
//
// - theme: the theme to use from now on.
//
// ```jai
// #import "Math";
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// custom := default_theme();
// custom.accent = hex(0xFF5500);
// set_theme(custom);
// assert(theme().accent == custom.accent);
// pop_ui();
// ```
set_theme :: (theme: Theme) {
    ui := context.ui;
    ui.theme_value = theme;
    set(*ui.theme_cell, theme);
}

// Replace the theme of `ui`, whether or not it has been made current yet. A UI made with `headless`
// or `run_app` starts with the theme its options name; this changes it at any time.
//
// - ui: the UI to restyle.
// - theme: the theme to use from now on.
//
// ```jai
// #import "Math";
// ui := headless();
// defer free(*ui);
// custom := default_theme();
// custom.accent = hex(0xFF5500);
// set_theme(*ui, custom);
// push_ui(*ui);
// assert(theme().accent == custom.accent);
// pop_ui();
// ```
set_theme :: (ui: *UI_State, theme: Theme) {
    push_ui(ui);
    defer pop_ui();

    set_theme(theme);
}

// The theme of the UI being built. Read inside a binding or a paint procedure it makes that
// binding depend on the theme.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// accent := theme().accent;
// pop_ui();
// ```
theme :: () -> *Theme {
    ui := context.ui;
    track(*ui.reactive, *ui.theme_cell);
    return *ui.theme_cell.value;
}
