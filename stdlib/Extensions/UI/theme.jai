// Colours, sizes and spacing widgets take unless a style says otherwise.

// The built-in palettes for `default_theme`.
//
// ```jai
// light := default_theme(.LIGHT);
// dark := default_theme(.DARK);
// assert(light.background != dark.background);
// assert(default_theme(.MIDNIGHT).background != dark.background);
// ```
Theme_Mode :: enum u8 {
    DARK; // neutral dark greys; colour only where it means something
    LIGHT; // neutral light greys
    MIDNIGHT; // deep blue with a violet accent
    HIGH_CONTRAST; // black and white, a yellow accent, thicker outlines
}

// The look of the library's widgets: every colour, size and space they use. Change fields and call
// `set_theme` to restyle everything, with the UI running: what read the theme paints or lays out
// again and nothing else does. `theme_to_json` and `theme_from_json` save and load one.
//
// ```jai
// t := default_theme();
// t.accent = rgb(255, 85, 0);
// t.padding = 12;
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
    success: Color;
    surface_overlay: Color; // popups, menus and tooltips
    outline_strong: Color; // the border of a control
    shadow: Color; // under popups and raised controls
    highlight: Color; // the inner line along the top of a raised control
    font_size: float = 13;
    mono_size: float = 12;
    radius: float = 6; // controls
    radius_large: float = 8; // panels, popups and menus
    radius_small: float = 4; // list items and check boxes
    padding: float = 8; // inside a control
    gap: float = 8; // between controls
    item_padding: float = 3; // above and below a list item's text, and beside a tab's close button
    tab_padding: float = 6; // above and below a tab's text, and between its parts
    field_padding: float = 5; // above and below the text of a text field
    border_width: float = 1; // a field's border and a focused control's outline
    control_size: float = 16; // an icon and a slider; a check box is a little smaller
    icon_size: float = 13; // the check mark and other glyph icons
    divider_size: float = 6; // the draggable bar of a split: the gap between its panes and where the pointer grabs it
}

// The built-in theme for `mode`.
//
// - mode: dark or light colours.
//
// ```jai
// ui := headless(.{ theme = .LIGHT });
// defer free(*ui);
// push_ui(*ui);
// assert(theme().background == default_theme(.LIGHT).background);
// pop_ui();
// ```
default_theme :: (mode: Theme_Mode = .DARK) -> Theme {
    theme: Theme;

    if mode == .MIDNIGHT {
        theme.background = palette_color(0x0F1220);
        theme.surface = palette_color(0x161A2B);
        theme.surface_raised = palette_color(0x1F2438);
        theme.surface_hover = palette_color(0x293050);
        theme.surface_pressed = palette_color(0x1A2038);
        theme.text = palette_color(0xDDE3F5);
        theme.text_muted = palette_color(0x7F89AE);
        theme.accent = palette_color(0x8B7CF6);
        theme.accent_text = palette_color(0xFFFFFF);
        theme.outline = palette_color(0x2C3354);
        theme.selection = palette_color(0x8B7CF6, 0.38);
        theme.caret = palette_color(0xF0F3FF);
        theme.error = palette_color(0xFF6B7A);
        theme.warning = palette_color(0xF2C265);
    } else if mode == .HIGH_CONTRAST {
        theme.background = palette_color(0x000000);
        theme.surface = palette_color(0x0A0A0A);
        theme.surface_raised = palette_color(0x1A1A1A);
        theme.surface_hover = palette_color(0x2E2E2E);
        theme.surface_pressed = palette_color(0x111111);
        theme.text = palette_color(0xFFFFFF);
        theme.text_muted = palette_color(0xC8C8C8);
        theme.accent = palette_color(0xFFD400);
        theme.accent_text = palette_color(0x000000);
        theme.outline = palette_color(0xFFFFFF);
        theme.selection = palette_color(0xFFD400, 0.45);
        theme.caret = palette_color(0xFFFFFF);
        theme.error = palette_color(0xFF5555);
        theme.warning = palette_color(0xFFD400);
        theme.border_width = 2;
        theme.font_size = 15;
    } else if mode == .DARK {
        // Neutral greys; colour comes from icons, axes and states, not from the chrome.
        theme.background = palette_color(0x111111);
        theme.surface = palette_color(0x181818);
        theme.surface_raised = palette_color(0x222222);
        theme.surface_hover = palette_color(0x2A2A2A);
        theme.surface_pressed = palette_color(0x1D1D1D);
        theme.surface_overlay = palette_color(0x1F1F1F, 0.985);
        theme.text = palette_color(0xEDEDED, 0.92);
        theme.text_muted = palette_color(0xEDEDED, 0.52);
        theme.accent = palette_color(0xE4E4E4);
        theme.accent_text = palette_color(0x141414);
        theme.outline = palette_color(0xFFFFFF, 0.065);
        theme.outline_strong = palette_color(0xFFFFFF, 0.11);
        theme.selection = palette_color(0xFFFFFF, 0.2);
        theme.caret = palette_color(0xF2F2F2);
        theme.error = palette_color(0xF07171);
        theme.warning = palette_color(0xE8B455);
        theme.success = palette_color(0x5CC68D);
        theme.shadow = palette_color(0x000000, 0.55);
        theme.highlight = palette_color(0xFFFFFF, 0.05);
    } else {
        theme.background = palette_color(0xEDEDED);
        theme.surface = palette_color(0xF6F6F6);
        theme.surface_raised = palette_color(0xFFFFFF);
        theme.surface_hover = palette_color(0xEFEFEF);
        theme.surface_pressed = palette_color(0xE5E5E5);
        theme.surface_overlay = palette_color(0xFFFFFF, 0.99);
        theme.text = palette_color(0x171717, 0.92);
        theme.text_muted = palette_color(0x171717, 0.55);
        theme.accent = palette_color(0x1C1C1C);
        theme.accent_text = palette_color(0xFFFFFF);
        theme.outline = palette_color(0x000000, 0.08);
        theme.outline_strong = palette_color(0x000000, 0.14);
        theme.selection = palette_color(0x000000, 0.14);
        theme.caret = palette_color(0x171717);
        theme.error = palette_color(0xD14343);
        theme.warning = palette_color(0xB07A1C);
        theme.success = palette_color(0x2A9461);
        theme.shadow = palette_color(0x000000, 0.18);
        theme.highlight = palette_color(0xFFFFFF, 0.9);
    }

    // The older palettes leave the newer colours to follow from the ones they set.
    if theme.surface_overlay.a == 0 theme.surface_overlay = theme.surface_raised;
    if theme.outline_strong.a == 0 theme.outline_strong = theme.outline;
    if theme.shadow.a == 0 theme.shadow = palette_color(0x000000, 0.5);
    if theme.highlight.a == 0 theme.highlight = palette_color(0xFFFFFF, 0.06);
    if theme.success.a == 0 theme.success = palette_color(0x4CC38A);

    return theme;
}

// A copy of `theme` with every length (text sizes, corner radii, padding, gaps, control and icon
// sizes) multiplied by `factor`. Colours and the border width stay. An app that wants larger text
// everywhere starts from this instead of changing each size.
//
// - theme: the theme to scale.
// - factor: 1 keeps it; 1.1 makes text 10% larger.
//
// ```jai
// bigger := scaled_theme(default_theme(), 1.5);
// assert(bigger.font_size == 1.5 * default_theme().font_size);
// assert(bigger.accent == default_theme().accent);
// ```
scaled_theme :: (theme: Theme, factor: float) -> Theme {
    result := theme;

    result.font_size *= factor;
    result.mono_size *= factor;
    result.radius *= factor;
    result.radius_large *= factor;
    result.radius_small *= factor;
    result.padding *= factor;
    result.gap *= factor;
    result.item_padding *= factor;
    result.tab_padding *= factor;
    result.field_padding *= factor;
    result.control_size *= factor;
    result.icon_size *= factor;
    result.divider_size *= factor;

    return result;
}

// The size the editors scale the built-in theme by: body text is 14.3 points at zoom 1.
EDITOR_THEME_SCALE :: 1.1;

// The theme of the editors built on this library: the built-in theme for `mode`, scaled by `EDITOR_THEME_SCALE`.
//
// ```jai
// assert(editor_theme().font_size == EDITOR_THEME_SCALE * default_theme().font_size);
// ```
editor_theme :: (mode: Theme_Mode = .DARK) -> Theme {
    return scaled_theme(default_theme(mode), EDITOR_THEME_SCALE);
}

// The size of secondary text: a point under body text. It reads the current UI's theme.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(small_size() == theme().font_size - 1);
// pop_ui();
// ```
small_size :: () -> float {
    return theme().font_size - 1;
}

// The size of captions and keycaps: two points under body text. It reads the current UI's theme.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(caption_size() == theme().font_size - 2);
// pop_ui();
// ```
caption_size :: () -> float {
    return theme().font_size - 2;
}

// Replace the theme of the UI being built. Every binding and paint procedure that read the theme
// runs again, and nothing else does.
//
// - theme: the theme to use from now on.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// custom := default_theme();
// custom.accent = rgb(255, 85, 0);
// set_theme(custom);
// assert(theme().accent == custom.accent);
// pop_ui();
// ```
set_theme :: (theme: Theme) {
    ui := root_ui(context.ui);
    ui.theme_value = theme;
    for ui.windows it.ui.theme_value = theme;
    set(*ui.theme_cell, theme);
}

// Replace the theme of `ui`, whether or not it has been made current yet. A UI made with `headless`
// or `run_app` starts with the theme its options name; this changes it at any time.
//
// - ui: the UI to restyle.
// - theme: the theme to use from now on.
//
// ```jai
// ui := headless();
// defer free(*ui);
// custom := default_theme();
// custom.accent = rgb(255, 85, 0);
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
    ui := root_ui(context.ui);
    track(*ui.reactive, *ui.theme_cell);
    return *ui.theme_cell.value;
}

// A colour as `#RRGGBB`, or `#RRGGBBAA` when it is not opaque. The text lives in temporary storage.
//
// - color: the colour to write.
//
// ```jai
// assert(color_hex(rgb(255, 128, 0)) == "#FF8000");
// assert(color_hex(rgb(0, 0, 255, 128)) == "#0000FF80");
// ```
color_hex :: (color: Color) -> string {
    digits :: "0123456789ABCDEF";
    bytes := to_srgba8(color);
    values := u8.[bytes.r, bytes.g, bytes.b, bytes.a];
    builder: String_Builder;
    builder.allocator = temp;
    append(*builder, "#");
    count := ifx bytes.a == 255 then 3 else 4;

    for 0..count - 1 {
        append(*builder, digits[values[it] / 16]);
        append(*builder, digits[values[it] % 16]);
    }

    return builder_to_string(*builder,, temp);
}

// A colour from `#RRGGBB` or `#RRGGBBAA`. The second result is false when the text is neither.
//
// - text: the colour, with a leading `#`.
//
// ```jai
// color, ok := parse_color("#FF8000");
// assert(ok && color == rgb(255, 128, 0));
// _, ok = parse_color("orange");
// assert(!ok);
// ```
parse_color :: (text: string) -> Color, bool {
    if (text.count != 7 && text.count != 9) || text[0] != #char "#" return .{}, false;

    bytes, ok := from_hex(text);

    if !ok return .{}, false;

    return to_linear(bytes), true;
}

// The theme as JSON: each colour as a hex string (8 bits a channel) and each size as a number. Release the text
// with `free`.
//
// - theme: the theme to write.
// - pretty: indent the text and put every field on its own line.
//
// ```jai
// text := theme_to_json(default_theme(.MIDNIGHT));
// defer free(text);
// loaded, error := theme_from_json(text);
// assert(error == "");
// assert(loaded.accent == default_theme(.MIDNIGHT).accent);
// ```
theme_to_json :: (theme: Theme, pretty := true) -> string {
    object := Json.json_object();

    defer Json.free_json(*object);

    for THEME_COLORS {
        Json.set(*object, it.name, Json.json_string(color_hex(<<cast(*Color) (cast(*u8) *theme + it.offset))));
    }

    for THEME_SIZES {
        Json.set(*object, it.name, Json.json_float(cast(float64) <<cast(*float) (cast(*u8) *theme + it.offset)));
    }

    return Json.to_json(object, pretty);
}

// Read a theme written by `theme_to_json`. A field the text leaves out keeps its value in `base`; a
// field that is not a theme field, or has the wrong kind of value, is an error.
//
// - text: the JSON text.
// - base: the theme the text changes. By default the dark theme.
//
// Returns the theme and an error message, empty when all went well; after an error the theme is `base`.
//
// ```jai
// loaded, error := theme_from_json("{\"accent\": \"#FF5500\", \"padding\": 12}");
// assert(error == "");
// assert(loaded.accent == rgb(255, 85, 0) && loaded.padding == 12);
// assert(loaded.background == default_theme().background);
//
// _, error = theme_from_json("{\"acent\": \"#FF5500\"}");
// assert(error != "");
// ```
theme_from_json :: (text: string, base: Theme = default_theme()) -> Theme, string {
    tree, parsed := Json.from_json(Json.Json_Value, text);

    defer Json.free_json(*tree);

    if parsed.kind != .NONE return base, tprint("theme JSON: %", parsed.message);

    if tree.kind != .OBJECT return base, "theme JSON: expected an object";

    result := base;

    for member: tree.members {
        found := false;

        for THEME_COLORS if it.name == member.key {
            found = true;

            if member.value.kind != .STRING return base, tprint("theme JSON: \"%\" is a colour, written as \"#RRGGBB\"", member.key);

            color, ok := parse_color(member.value.text);

            if !ok return base, tprint("theme JSON: \"%\" is not a colour: %", member.key, member.value.text);

            <<cast(*Color) (cast(*u8) *result + it.offset) = color;
        }

        for THEME_SIZES if it.name == member.key {
            found = true;

            if member.value.kind != .NUMBER return base, tprint("theme JSON: \"%\" is a size, written as a number", member.key);

            <<cast(*float) (cast(*u8) *result + it.offset) = cast(float) Json.as_float64(*member.value);
        }

        if !found return base, tprint("theme JSON: \"%\" is not a theme field", member.key);
    }

    return result, "";
}

#scope_module

Theme_Field :: struct {
    name: string;
    offset: int;
}

// The fields of `Theme` by kind, found from the struct itself so a new field is saved and loaded without more code.
THEME_COLORS :: #run theme_fields(true);
THEME_SIZES :: #run theme_fields(false);

theme_fields :: (colors: bool) -> [] Theme_Field {
    fields: [..] Theme_Field;
    info := cast(*Type_Info_Struct) type_info(Theme);

    for info.members {
        is_color := it.type == type_info(Color);

        if is_color == colors && (is_color || it.type == type_info(float)) {
            array_add(*fields, .{ it.name, it.offset_in_bytes });
        }
    }

    return fields;
}

// A colour of the built-in palettes: sRGB `0xRRGGBB` and an alpha from 0 to 1.
palette_color :: (rrggbb: u32, alpha: float = 1) -> Color {
    bytes := from_hex_rgb(rrggbb);

    return with_alpha(to_linear(bytes), alpha);
}
