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
    text: Color; // body text: labels, file names, list rows
    text_muted: Color; // hints, line numbers and other text that should recede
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
    info: Color; // notes and hints; the accent colour when a theme leaves it out
    sidebar: Color; // the side bar's surface: file trees and other lists beside the editor
    editor_surface: Color; // behind text being edited
    panel: Color; // the surface of a panel: the terminal, the problems list and other docked views
    panel_outline: Color; // the thin line around a docked panel; the text colour at low alpha when a theme leaves it out
    ansi_black: Color; // the sixteen terminal colours; `terminal_view` draws a session with them
    ansi_red: Color;
    ansi_green: Color;
    ansi_yellow: Color;
    ansi_blue: Color;
    ansi_magenta: Color;
    ansi_cyan: Color;
    ansi_white: Color;
    ansi_bright_black: Color;
    ansi_bright_red: Color;
    ansi_bright_green: Color;
    ansi_bright_yellow: Color;
    ansi_bright_blue: Color;
    ansi_bright_magenta: Color;
    ansi_bright_cyan: Color;
    ansi_bright_white: Color;
    syntax_keyword: Color; // code colours, by `Syntax_Role`: `if`, `struct`, `return`
    syntax_type: Color; // `int`, `Vector3` and other type names
    syntax_function: Color; // procedure names
    syntax_variable: Color; // plain names
    syntax_constant: Color; // `true`, `null` and names declared with `::`
    syntax_number: Color;
    syntax_string: Color;
    syntax_comment: Color;
    syntax_directive: Color; // `#run`, `#import` and the other `#` words
    syntax_operator: Color;
    syntax_punctuation: Color;
    syntax_property: Color; // the roles a language server tells apart; each follows a role above when a theme leaves it out
    syntax_parameter: Color;
    syntax_macro: Color;
    syntax_namespace: Color;
    syntax_type_parameter: Color;
    syntax_enum_member: Color;
    syntax_decorator: Color;
    syntax_format_specifier: Color;
    text_strong: Color; // titles and what is current: the open tab, a heading, a matched letter; brighter than `text`
    text_secondary: Color; // between `text` and `text_muted`: tabs that are not open, a row's detail
    accent_soft: Color; // the accent colour as a wash: a selected row, the open tab's underlay
    font_size: float = 13;
    mono_size: float = 12;
    caption_size: float = 11; // small print: the status bar, shortcuts, section labels and counts
    title_size: float = 15; // pane headers, dialog titles and the empty-state title; drawn semibold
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
    popup_width: float = 480; // the widest a popup of text, such as a diagnostic under the pointer, grows before its text wraps
    divider_size: float = 6; // the draggable bar of a split: the gap between its panes and where the pointer grabs it
    panel_radius: float = 10; // the corners of a docked panel
    panel_gap: float = 3; // between docked panels and the window edge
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
        theme.caption_size = 12;
        theme.title_size = 18;
    } else if mode == .DARK {
        // Neutral greys with one restrained slate-blue accent for focus and selection; other colour comes from icons, axes and states.
        theme.background = palette_color(0x111111);
        theme.surface = palette_color(0x181818);
        theme.surface_raised = palette_color(0x222222);
        theme.surface_hover = palette_color(0x2A2A2A);
        theme.surface_pressed = palette_color(0x1D1D1D);
        theme.surface_overlay = palette_color(0x1F1F1F, 0.985);
        theme.text = palette_color(0xD6D6D6);
        theme.text_muted = palette_color(0x808080);
        theme.text_strong = palette_color(0xFFFFFF);
        theme.text_secondary = palette_color(0xA6A6A6);
        theme.accent = palette_color(0x7C93C4);
        theme.accent_text = palette_color(0x0B1220);
        theme.outline = palette_color(0xFFFFFF, 0.065);
        theme.outline_strong = palette_color(0xFFFFFF, 0.11);
        theme.selection = palette_color(0x7C93C4, 0.3);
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
        theme.text_muted = palette_color(0x171717, 0.72);
        theme.accent = palette_color(0x4F6699);
        theme.accent_text = palette_color(0xFFFFFF);
        theme.text_strong = palette_color(0x000000);
        theme.outline = palette_color(0x000000, 0.08);
        theme.outline_strong = palette_color(0x000000, 0.14);
        theme.selection = palette_color(0x4F6699, 0.22);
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

    fill_roles(*theme);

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
    result.caption_size *= factor;
    result.title_size *= factor;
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
    result.popup_width *= factor;
    result.divider_size *= factor;
    result.panel_radius *= factor;
    result.panel_gap *= factor;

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

// What a piece of code is, for colouring it: each role has a colour in the theme, `syntax_` followed
// by the role's name. The first eleven are what a lexer sees; the rest are what a language server adds.
//
// ```jai
// t := default_theme();
// assert(syntax_color(*t, .KEYWORD) == t.syntax_keyword);
// ```
Syntax_Role :: enum u8 {
    KEYWORD;
    TYPE;
    FUNCTION;
    VARIABLE;
    CONSTANT;
    NUMBER;
    STRING;
    COMMENT;
    DIRECTIVE; // `#run`, `#import` and the other `#` words
    OPERATOR;
    PUNCTUATION;
    PROPERTY; // a struct member
    PARAMETER;
    MACRO; // a procedure declared `#expand`
    NAMESPACE; // a module name
    TYPE_PARAMETER; // `$T`
    ENUM_MEMBER;
    DECORATOR; // a note, `@name`
    FORMAT_SPECIFIER; // `%` in the format string of a print call
}

// The colour a theme gives a code role.
//
// - theme: the theme to read.
// - role: what the text is.
//
// ```jai
// t := default_theme(.LIGHT);
// assert(syntax_color(*t, .COMMENT) == t.syntax_comment);
// assert(syntax_color(*t, .STRING) != syntax_color(*t, .NUMBER));
// ```
syntax_color :: (theme: *Theme, role: Syntax_Role) -> Color {
    if role == {
        case .KEYWORD; return theme.syntax_keyword;
        case .TYPE; return theme.syntax_type;
        case .FUNCTION; return theme.syntax_function;
        case .VARIABLE; return theme.syntax_variable;
        case .CONSTANT; return theme.syntax_constant;
        case .NUMBER; return theme.syntax_number;
        case .STRING; return theme.syntax_string;
        case .COMMENT; return theme.syntax_comment;
        case .DIRECTIVE; return theme.syntax_directive;
        case .OPERATOR; return theme.syntax_operator;
        case .PUNCTUATION; return theme.syntax_punctuation;
        case .PROPERTY; return theme.syntax_property;
        case .PARAMETER; return theme.syntax_parameter;
        case .MACRO; return theme.syntax_macro;
        case .NAMESPACE; return theme.syntax_namespace;
        case .TYPE_PARAMETER; return theme.syntax_type_parameter;
        case .ENUM_MEMBER; return theme.syntax_enum_member;
        case .DECORATOR; return theme.syntax_decorator;
        case; return theme.syntax_format_specifier;
    }
}

// The modifiers of a language server's semantic token, in the order of its legend (bit 0 is `declaration`).
//
// ```jai
// modifiers := Semantic_Modifiers.READONLY | .DECLARATION;
// assert((modifiers & .READONLY) != 0);
// ```
Semantic_Modifiers :: enum_flags u32 {
    DECLARATION;
    READONLY;
    MACRO;
    DOCUMENTATION;
    DEPRECATED;
    TEST;
}

// The code role of a semantic token, from the type name and modifiers `jailsp` sends. A read-only
// variable is a constant and a procedure with the macro modifier is a macro. The second result is
// false for a type the theme has no role for.
//
// - token_type: the name from the server's legend: `"function"`, `"enumMember"`.
// - modifiers: the token's modifiers.
//
// ```jai
// role, known := syntax_role("variable", .READONLY);
// assert(known && role == .CONSTANT);
// role, known = syntax_role("typeParameter");
// assert(known && role == .TYPE_PARAMETER);
// _, known = syntax_role("lifetime");
// assert(!known);
// ```
syntax_role :: (token_type: string, modifiers: Semantic_Modifiers = 0) -> Syntax_Role, bool {
    if token_type == {
        case "keyword"; return .KEYWORD, true;
        case "string"; return .STRING, true;
        case "number"; return .NUMBER, true;
        case "variable"; return ifx modifiers & .READONLY then Syntax_Role.CONSTANT else .VARIABLE, true;
        case "function"; return ifx modifiers & .MACRO then Syntax_Role.MACRO else .FUNCTION, true;
        case "type"; return .TYPE, true;
        case "property"; return .PROPERTY, true;
        case "parameter"; return .PARAMETER, true;
        case "macro"; return .MACRO, true;
        case "operator"; return .OPERATOR, true;
        case "namespace"; return .NAMESPACE, true;
        case "typeParameter"; return .TYPE_PARAMETER, true;
        case "enumMember"; return .ENUM_MEMBER, true;
        case "decorator"; return .DECORATOR, true;
        case "formatSpecifier"; return .FORMAT_SPECIFIER, true;
    }

    return .VARIABLE, false;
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

// The size of captions, keycaps and other small print: the theme's `caption_size`. It reads the current UI's theme.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(caption_size() == theme().caption_size);
// assert(caption_size() < small_size());
// pop_ui();
// ```
caption_size :: () -> float {
    return theme().caption_size;
}

// The size of titles: the theme's `title_size`. Draw it semibold. It reads the current UI's theme.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(title_size() > theme().font_size);
// pop_ui();
// ```
title_size :: () -> float {
    return theme().title_size;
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
// field that is not a theme field, or has the wrong kind of value, is an error. So is a size that is
// negative or over 4096 points.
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
// _, error = theme_from_json("{\"font_size\": -5}");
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

            size, _ := Json.as_float64(*member.value);

            if !(size >= 0 && size <= MAX_THEME_SIZE) return base, tprint("theme JSON: \"%\" is from 0 to % points: %", member.key, MAX_THEME_SIZE, size);

            <<cast(*float) (cast(*u8) *result + it.offset) = cast(float) size;
        }

        if !found return base, tprint("theme JSON: \"%\" is not a theme field", member.key);
    }

    return result, "";
}

#scope_module

// The roles a palette leaves unset: the terminal colours follow the UI colours, the code colours a
// dark or light set depending on the window's brightness, and the semantic roles the lexical ones.
fill_roles :: (theme: *Theme) {
    if theme.info.a == 0 theme.info = theme.accent;
    if theme.sidebar.a == 0 theme.sidebar = theme.surface;
    if theme.editor_surface.a == 0 theme.editor_surface = theme.background;
    if theme.panel.a == 0 theme.panel = theme.sidebar;
    if theme.panel_outline.a == 0 theme.panel_outline = with_alpha(theme.text, 0.1);

    pole := ifx luminance(theme.background) < 0.2 then Color.{ 1, 1, 1, 1 } else Color.{ 0, 0, 0, 1 };

    if theme.text_strong.a == 0 theme.text_strong = mix_color(theme.text, pole, 0.7);
    if theme.text_secondary.a == 0 theme.text_secondary = mix_color(theme.text, theme.text_muted, 0.5);
    if theme.accent_soft.a == 0 theme.accent_soft = with_alpha(theme.accent, 0.18);

    white := Color.{ 1, 1, 1, 1 };
    bright := 0.22;
    magenta := mix_color(theme.accent, theme.error, 0.5);
    cyan := mix_color(theme.accent, theme.success, 0.5);

    if theme.ansi_black.a == 0 theme.ansi_black = theme.background;
    if theme.ansi_red.a == 0 theme.ansi_red = theme.error;
    if theme.ansi_green.a == 0 theme.ansi_green = theme.success;
    if theme.ansi_yellow.a == 0 theme.ansi_yellow = theme.warning;
    if theme.ansi_blue.a == 0 theme.ansi_blue = theme.accent;
    if theme.ansi_magenta.a == 0 theme.ansi_magenta = magenta;
    if theme.ansi_cyan.a == 0 theme.ansi_cyan = cyan;
    if theme.ansi_white.a == 0 theme.ansi_white = theme.text;
    if theme.ansi_bright_black.a == 0 theme.ansi_bright_black = mix_color(theme.background, theme.text, 0.4);
    if theme.ansi_bright_red.a == 0 theme.ansi_bright_red = mix_color(theme.ansi_red, white, bright);
    if theme.ansi_bright_green.a == 0 theme.ansi_bright_green = mix_color(theme.ansi_green, white, bright);
    if theme.ansi_bright_yellow.a == 0 theme.ansi_bright_yellow = mix_color(theme.ansi_yellow, white, bright);
    if theme.ansi_bright_blue.a == 0 theme.ansi_bright_blue = mix_color(theme.ansi_blue, white, bright);
    if theme.ansi_bright_magenta.a == 0 theme.ansi_bright_magenta = mix_color(theme.ansi_magenta, white, bright);
    if theme.ansi_bright_cyan.a == 0 theme.ansi_bright_cyan = mix_color(theme.ansi_cyan, white, bright);
    if theme.ansi_bright_white.a == 0 theme.ansi_bright_white = mix_color(theme.text, white, 0.6);

    dark := luminance(theme.background) < 0.2;

    if theme.syntax_keyword.a == 0 theme.syntax_keyword = palette_color(ifx dark then 0xC586C0 else 0xAF00DB);
    if theme.syntax_type.a == 0 theme.syntax_type = palette_color(ifx dark then 0x4EC9B0 else 0x267F99);
    if theme.syntax_function.a == 0 theme.syntax_function = palette_color(ifx dark then 0xDCDCAA else 0x795E26);
    if theme.syntax_variable.a == 0 theme.syntax_variable = theme.text;
    if theme.syntax_constant.a == 0 theme.syntax_constant = palette_color(ifx dark then 0x4FC1FF else 0x0070C1);
    if theme.syntax_number.a == 0 theme.syntax_number = palette_color(ifx dark then 0xB5CEA8 else 0x098658);
    if theme.syntax_string.a == 0 theme.syntax_string = palette_color(ifx dark then 0xCE9178 else 0xA31515);
    if theme.syntax_comment.a == 0 theme.syntax_comment = palette_color(ifx dark then 0x6A9955 else 0x008000);
    if theme.syntax_directive.a == 0 theme.syntax_directive = palette_color(ifx dark then 0x9CDCFE else 0x0451A5);
    if theme.syntax_operator.a == 0 theme.syntax_operator = theme.text;
    if theme.syntax_punctuation.a == 0 theme.syntax_punctuation = theme.text_muted;

    if theme.syntax_property.a == 0 theme.syntax_property = theme.syntax_variable;
    if theme.syntax_parameter.a == 0 theme.syntax_parameter = theme.syntax_variable;
    if theme.syntax_macro.a == 0 theme.syntax_macro = theme.syntax_directive;
    if theme.syntax_namespace.a == 0 theme.syntax_namespace = theme.syntax_type;
    if theme.syntax_type_parameter.a == 0 theme.syntax_type_parameter = theme.syntax_type;
    if theme.syntax_enum_member.a == 0 theme.syntax_enum_member = theme.syntax_constant;
    if theme.syntax_decorator.a == 0 theme.syntax_decorator = theme.syntax_directive;
    if theme.syntax_format_specifier.a == 0 theme.syntax_format_specifier = theme.syntax_operator;
}

// The largest size a theme file may set, in points: beyond any screen, and within what text can be drawn at.
MAX_THEME_SIZE :: 4096;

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
