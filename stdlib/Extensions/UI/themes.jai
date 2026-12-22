// The themes that come with the library. "Jacket Dark" and "Jacket Light" are the built-in palettes; the
// others are made from the published palettes of popular colour schemes and kept as theme files in `themes/`.

// One of the bundled themes.
//
// ```jai
// for bundled_themes() assert(it.id.count > 0 && it.name.count > 0);
// ```
Bundled_Theme :: struct {
    id: string; // the stable name to save, such as "catppuccin-mocha"
    name: string; // the name to show, such as "Catppuccin Mocha"
    dark: bool;
}

// The id of the theme the editors start with.
DEFAULT_THEME_ID :: "jacket-dark";

// The bundled themes, in the order a menu lists them: the built-in ones, then the others. The list lives in
// temporary storage.
//
// ```jai
// themes := bundled_themes();
// assert(themes[0].id == DEFAULT_THEME_ID);
// assert(themes.count >= 5);
// ```
bundled_themes :: () -> [] Bundled_Theme {
    list := NewArray(2 + BUNDLED_DATA_THEMES.count, Bundled_Theme,, temp);

    list[0] = .{ "jacket-dark", "Jacket Dark", true };
    list[1] = .{ "jacket-light", "Jacket Light", false };

    for BUNDLED_DATA_THEMES list[2 + it_index] = .{ it.id, it.name, it.dark };

    return list;
}

// The bundled theme `id`: its colours, with the sizes and spacing of `base`. The second result is false
// for an id that names no bundled theme, and the theme is then `base`.
//
// - id: a `Bundled_Theme.id`.
// - base: the theme whose lengths the result keeps; by default the editors' theme.
//
// ```jai
// nord, found := bundled_theme("nord");
// assert(found);
// assert(nord.font_size == editor_theme().font_size);
// assert(nord.background != editor_theme().background);
// _, found = bundled_theme("no-such-theme");
// assert(!found);
// ```
bundled_theme :: (id: string, base: Theme = editor_theme()) -> Theme, bool {
    if id == "jacket-dark" return with_colors(base, default_theme(.DARK)), true;
    if id == "jacket-light" return with_colors(base, default_theme(.LIGHT)), true;

    for BUNDLED_DATA_THEMES {
        if it.id != id continue;

        theme, error := theme_from_json(it.json, base);

        assert(error == "", "the theme file % is not a theme: %", id, error);

        return theme, true;
    }

    return base, false;
}

#scope_module

Bundled_Data :: struct {
    id: string;
    name: string;
    dark: bool;
    json: string;
}

#load "bundled_themes.jai";

// The text of a theme file, read at compile time (`#run,host`: the file is on this machine).
theme_file :: (path: string) -> string {
    text, ok := read_entire_file(path);

    assert(ok, "cannot read the bundled theme %", path);

    return text;
}

// `base` with every colour of `source`.
with_colors :: (base: Theme, source: Theme) -> Theme {
    result := base;

    for THEME_COLORS {
        <<cast(*Color) (cast(*u8) *result + it.offset) = <<cast(*Color) (cast(*u8) *source + it.offset);
    }

    return result;
}
