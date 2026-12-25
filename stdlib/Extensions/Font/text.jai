// Fonts, glyph rasterizing (FreeType), the glyph atlas and text measuring.
//
// Sizes are logical points. Glyphs are rasterized at `size * scale` pixels so text is sharp on a
// high-density display, and measured back in points. A font file is set to at most 65535 pixels; a larger
// size draws and measures as that one. A glyph too large for the atlas is measured but not drawn. A font without a
// face (`face == null`) has synthetic fixed metrics: layout and tests work without any font file or native library.

// Names a font in a `Text_System`. `.SANS` and `.MONO` are the default interface and code fonts, which
// `load_system_fonts` fills; `.SANS_SEMIBOLD` and `.MONO_SEMIBOLD` are their heavier faces, which draw as the
// regular font until a heavier face of the same family is found. Every other value comes from
// `load_font` or `load_font_data`. An id belongs to the text system that made it.
//
// ```jai
// style := Text_Style.{ font = .MONO, size = 14 };
// assert(style.font == .MONO);
// heading := Text_Style.{ font = .SANS_SEMIBOLD, size = 16 };
// assert(heading.font != style.font);
// ```
Font_Id :: enum u32 {
    SANS; // the interface font
    MONO; // the code font
    SANS_SEMIBOLD; // the interface font in a heavier weight, for titles and emphasis
    MONO_SEMIBOLD; // the code font in a heavier weight
}

// How heavy a font draws. `.SEMIBOLD` is the face of the font's family nearest weight 600 (the bold face when
// the family has no semibold), found when the system fonts load; a family with no heavier face draws as regular.
//
// ```jai
// assert(weighted(.SANS, .SEMIBOLD) == Font_Id.SANS_SEMIBOLD);
// assert(weighted(.MONO, .REGULAR) == Font_Id.MONO);
// ```
Font_Weight :: enum u8 {
    REGULAR;
    SEMIBOLD;
}

// The font `font` in `weight`: `.SANS` and `.MONO` become their heavier faces, and a font from `load_font`
// stays itself.
//
// - font: the font to draw.
// - weight: how heavy to draw it.
//
// ```jai
// style := Text_Style.{ font = weighted(.SANS, .SEMIBOLD), size = 16 };
// assert(style.font == .SANS_SEMIBOLD);
// ```
weighted :: (font: Font_Id, weight: Font_Weight) -> Font_Id {
    if weight == .REGULAR return font;
    if font == .SANS return .SANS_SEMIBOLD;
    if font == .MONO return .MONO_SEMIBOLD;

    return font;
}

// How text is drawn.
//
// ```jai
// style := Text_Style.{ size = 16 };
// assert(style.size == 16);
// ```
Text_Style :: struct {
    font: Font_Id;
    size: float = 14; // points
    color: Color = .{ 1, 1, 1, 1 };
}

#scope_module

// A loaded font file. Created by `load_font` and owned by the `Text_System`.
Font :: struct {
    face: FT_Face;
    shaper: *hb_font_t; // the same face for HarfBuzz, made when the font first shapes text
    data: [..] u8; // the file, which FreeType and HarfBuzz read from for the face's lifetime
    name: string;
    face_index: int; // which face of a collection
}

#scope_export

// Where a glyph is in the atlas and how to place it.
Glyph :: struct {
    advance: float; // pixels
    left: float; // pixels from the pen to the bitmap's left edge
    top: float; // pixels from the baseline up to the bitmap's top edge
    width: float; // bitmap size in pixels
    height: float;
    u0: float;
    v0: float;
    u1: float;
    v1: float;
    visible: bool; // false: nothing to draw (a space)
    font: int; // the position in `Text_System.fonts` of the font that drew it
    index: u32; // its glyph index in that font
    pixels: int; // the pixel size it was rasterized at
}

// How many positions across a pixel a glyph is drawn at. A glyph is rasterized once for each of them, so text
// placed between two pixels keeps its even spacing instead of snapping to a whole pixel.
SUBPIXEL_PHASES :: 4;

// Vertical metrics in points.
Font_Metrics :: struct {
    ascent: float;
    descent: float;
    line_height: float;
}

// The glyph atlas: a one-channel texture filled row by row, uploaded by the renderer when
// `version` changes.
Atlas :: struct {
    width: int = 1024;
    height: int = 1024;
    pixels: [..] u8;
    pen_x: int;
    pen_y: int;
    row_height: int;
    version: int; // changes whenever pixels do
    full: bool; // ran out of room; the cache is cleared at the start of the next frame
}

#scope_export

// Everything text needs: fonts, the glyph cache and the atlas.
Text_System :: struct {
    library: FT_Library;
    fonts: [..] *Font; // every loaded font; a `Font_Id` past MONO names one by position
    sans: int = -1; // the position in `fonts` of SANS, or -1 before one is set
    mono: int = -1; // the same for MONO; -1 makes MONO the sans font
    sans_strong: int = -1; // the position in `fonts` of SANS_SEMIBOLD; -1 draws it in the regular font
    mono_strong: int = -1; // the same for MONO_SEMIBOLD
    fallbacks: [..] int; // positions in `fonts` searched, in order, for a glyph the font lacks
    glyphs: Table(u64, Glyph);
    metrics: Table(u64, Font_Metrics);
    kerning: Table(u64, float); // pair adjustments in device pixels
    atlas: Atlas;
    sdf_glyphs: Table(u64, Sdf_Glyph);
    sdf_atlas: Atlas = .{ width = SDF_ATLAS_SIZE, height = SDF_ATLAS_SIZE }; // for `get_sdf_glyph`
    scale: float = 1; // device pixels per point
    runs: Table(u64, *Shaped_Run); // strings already shaped, by font, size and text
    runs_shaped: s64; // strings `shaped_run` has had to shape, not found among `runs`
    sdf_runs: Table(u64, *Sdf_Run); // strings already shaped for SDF glyphs, by text, fonts and direction
    shaping: *hb_buffer_t; // the buffer HarfBuzz shapes in, made on first use
    run_allocator: Allocator; // where shaped runs are made; set before the first run, or `context.allocator` is used
    oversized_glyph_logged: bool; // a glyph the atlas cannot hold has been reported
    glyph_lookups: int; // `get_glyph` calls since the system was made, for tests and benches
    kerning_lookups: int; // `pair_kerning` calls that reached the cache
}

// Open the font file at `path` and return its id. The same path and face loaded again returns the
// same id without reading the file, so it is cheap to call where the font is used. Returns false when
// the file cannot be read or parsed.
//
// - text: the text system to add the font to.
// - path: the font file to read.
// - face_index: which face of a `.ttc` collection; `font_info` says how many a file holds.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
//
// font, ok := load_font(*text, "fonts/Inter-Regular.ttf");
// if !ok print("font missing\n");
// style := Text_Style.{ font = font, size = 16 };
// ```
load_font :: (text: *Text_System, path: string, face_index: int = 0) -> Font_Id, bool {
    for text.fonts {
        if it.face && it.face_index == face_index && it.name == path return font_id(it_index), true;
    }

    data, ok := read_entire_file(path);
    if !ok return .SANS, false;

    return load_font_data(text, data, path, face_index);
}

// Open a font from bytes (which the text system keeps and frees). The same bytes and face loaded again
// return the same id.
//
// - text: the text system to add the font to.
// - data: the font file's bytes. The call takes ownership: it copies them and frees `data`, even on
//   failure.
// - name: a label for the font, copied.
// - face_index: which face of a `.ttc` collection, from 0. A negative one is refused.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
// #import "File";
//
// data := read_entire_file("fonts/Inter-Regular.ttf");
// font, ok := load_font_data(*text, data, "Inter");
// ```
load_font_data :: (text: *Text_System, data: string, name: string = "", face_index: int = 0) -> Font_Id, bool {
    // To FreeType a negative index asks how many faces there are; the handle it gives draws nothing.
    if face_index < 0 {
        free(data.data);
        return .SANS, false;
    }

    for text.fonts {
        if it.face && it.face_index == face_index && string.{ it.data.count, it.data.data } == data {
            free(data.data);

            return font_id(it_index), true;
        }
    }

    if !text.library {
        if FT_Init_FreeType(*text.library) != 0 {
            free(data.data);
            return .SANS, false;
        }
    }

    font := New(Font);

    array_resize(*font.data, data.count);
    memcpy(font.data.data, data.data, data.count);
    free(data.data);
    font.name = copy_string(name);
    font.face_index = face_index;

    if FT_New_Memory_Face(text.library, font.data.data, cast(FT_Long) font.data.count, cast(FT_Long) face_index, *font.face) != 0 {
        array_free(font.data);
        free(font.name.data);
        free(font);
        return .SANS, false;
    }

    array_add(*text.fonts, font);
    clear_runs(text);

    return font_id(text.fonts.count - 1), true;
}

// Make `.SANS` or `.MONO` mean `font`: the text already styled with it changes with the next frame.
//
// - text: the text system.
// - role: `.SANS` or `.MONO`.
// - font: a font from `load_font`.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
//
// code, ok := load_font(*text, "fonts/JetBrainsMono-Regular.ttf");
// if ok set_default_font(*text, .MONO, code);
// ```
set_default_font :: (text: *Text_System, role: Font_Id, font: Font_Id) {
    assert(role == .SANS || role == .MONO, "set_default_font: role must be .SANS or .MONO");

    index := font_index(text, font);

    if role == .SANS {
        text.sans = index;
        text.sans_strong = -1;
    } else {
        text.mono = index;
        text.mono_strong = -1;
    }

    forget_glyphs(text);
}

// Search `font` for glyphs that the requested font lacks, after the default font (`.SANS`) and the
// fallbacks added before it. A glyph that no font has draws the requested font's `.notdef` glyph.
//
// - text: the text system.
// - font: a font from `load_font`, or `.SANS` or `.MONO`.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
//
// symbols, ok := load_font(*text, "fonts/Symbols.ttf");
// if ok add_fallback(*text, symbols);
// ```
add_fallback :: (text: *Text_System, font: Font_Id) {
    index := font_index(text, font);

    for text.fallbacks if it == index return;

    array_add(*text.fallbacks, index);
    forget_glyphs(text);
}

// Use a fixed-metrics font (no glyphs are drawn) for SANS and MONO.
//
// - text: the text system to add the font to.
//
// ```jai
// text: Text_System;
// defer free(*text);
// width := text_width(*text, "abcde", .{ size = 10 });
// assert(width == 30); // every character is 0.6 of the size wide
// ```
add_synthetic_font :: (text: *Text_System) {
    array_add(*text.fonts, New(Font));
    text.sans = text.fonts.count - 1;
    text.mono = text.sans;
    clear_runs(text);
}

// Load the platform's usual fonts: a sans font for `.SANS`, a monospace font for `.MONO`, then a few
// fallbacks for symbols and CJK. Fonts loaded before stay loaded. The environment variables `JAI_UI_FONT` and
// `JAI_UI_MONO_FONT` name font files that are tried first for the sans and monospace fonts.
//
// Returns "" on success. When no sans or no monospace font can be loaded it returns a message that
// names the font and says to set `JAI_UI_FONT` or `JAI_UI_MONO_FONT`, and changes nothing, so
// the caller decides (`add_synthetic_font` gives fixed metrics without glyphs).
//
// - text: the text system to fill.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
// error := load_system_fonts(*text);
// assert(error == "", error);
// ```
load_system_fonts :: (text: *Text_System) -> string {
    sans, mono, fallback := system_font_files();

    return load_fonts_from(text, sans, mono, fallback);
}

// The font files `load_system_fonts` tries, in order, in temporary storage: `JAI_UI_FONT` and `JAI_UI_MONO_FONT`
// when they are set, then the platform's usual files. Files that do not exist are listed too. A program built for
// the browser lists every platform's files, which its compile-time code can read.
//
// ```jai
// sans, mono, fallback := system_font_files();
// assert(sans.count > 0 && mono.count > 0);
// ```
system_font_files :: () -> sans: [] string, mono: [] string, fallback: [] string {
    sans_paths: [..] string;
    mono_paths: [..] string;
    fallback_paths: [..] string;

    sans_paths.allocator = temp;
    mono_paths.allocator = temp;
    fallback_paths.allocator = temp;

    sans, _ := Env.read_variable("JAI_UI_FONT");
    mono, _ := Env.read_variable("JAI_UI_MONO_FONT");

    if sans.count array_add(*sans_paths, sans);
    if mono.count array_add(*mono_paths, mono);

    #if OS == .MACOS || OS == .WASM {
        array_add(*sans_paths, "/System/Library/Fonts/HelveticaNeue.ttc");
        array_add(*sans_paths, "/System/Library/Fonts/SFNS.ttf");
        array_add(*sans_paths, "/System/Library/Fonts/Helvetica.ttc");
        array_add(*mono_paths, "/System/Library/Fonts/Menlo.ttc");
        array_add(*mono_paths, "/System/Library/Fonts/SFNSMono.ttf");
        array_add(*fallback_paths, "/System/Library/Fonts/Apple Symbols.ttf");
        array_add(*fallback_paths, "/System/Library/Fonts/Supplemental/Arial Unicode.ttf");
    }

    #if OS == .WINDOWS || OS == .WASM {
        array_add(*sans_paths, "C:/Windows/Fonts/segoeui.ttf");
        array_add(*sans_paths, "C:/Windows/Fonts/arial.ttf");
        array_add(*mono_paths, "C:/Windows/Fonts/consola.ttf");
        array_add(*mono_paths, "C:/Windows/Fonts/cour.ttf");
        array_add(*fallback_paths, "C:/Windows/Fonts/seguisym.ttf");
    }

    #if OS != .MACOS && OS != .WINDOWS {
        array_add(*sans_paths, "/usr/share/fonts/opentype/inter/Inter-Regular.otf");
        array_add(*sans_paths, "/usr/share/fonts/inter/Inter-Regular.otf");
        array_add(*sans_paths, "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf");
        array_add(*sans_paths, "/usr/share/fonts/noto/NotoSans-Regular.ttf");
        array_add(*sans_paths, "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf");
        array_add(*sans_paths, "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
        array_add(*sans_paths, "/usr/share/fonts/dejavu/DejaVuSans.ttf");
        array_add(*sans_paths, "/usr/share/fonts/TTF/DejaVuSans.ttf");
        array_add(*sans_paths, "/usr/share/fonts/liberation/LiberationSans-Regular.ttf");
        array_add(*mono_paths, "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf");
        array_add(*mono_paths, "/usr/share/fonts/noto/NotoSansMono-Regular.ttf");
        array_add(*mono_paths, "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf");
        array_add(*mono_paths, "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf");
        array_add(*mono_paths, "/usr/share/fonts/dejavu/DejaVuSansMono.ttf");
        array_add(*mono_paths, "/usr/share/fonts/TTF/DejaVuSansMono.ttf");
        array_add(*mono_paths, "/usr/share/fonts/liberation/LiberationMono-Regular.ttf");
    }

    return sans_paths, mono_paths, fallback_paths;
}

#scope_module

// Files that may hold a heavier face of the interface font or the code font, tried after the faces in the
// font's own file. A file is used only when its family is the one `load_system_fonts` chose.
strong_font_files :: (sans: bool) -> [] string {
    paths: [..] string;
    paths.allocator = temp;

    #if OS != .MACOS && OS != .WINDOWS {
        if sans {
            array_add(*paths, "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf");
            array_add(*paths, "/usr/share/fonts/inter/Inter-SemiBold.otf");
            array_add(*paths, "/usr/share/fonts/opentype/inter/Inter-Bold.otf");
            array_add(*paths, "/usr/share/fonts/inter/Inter-Bold.otf");
            array_add(*paths, "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf");
            array_add(*paths, "/usr/share/fonts/noto/NotoSans-SemiBold.ttf");
            array_add(*paths, "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/noto/NotoSans-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf");
            array_add(*paths, "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/liberation/LiberationSans-Bold.ttf");
        } else {
            array_add(*paths, "/usr/share/fonts/truetype/noto/NotoSansMono-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/noto/NotoSansMono-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/truetype/ubuntu/UbuntuMono-B.ttf");
            array_add(*paths, "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf");
            array_add(*paths, "/usr/share/fonts/liberation/LiberationMono-Bold.ttf");
        }
    }

    #if OS == .WINDOWS {
        if sans {
            array_add(*paths, "C:/Windows/Fonts/seguisb.ttf");
            array_add(*paths, "C:/Windows/Fonts/segoeuib.ttf");
            array_add(*paths, "C:/Windows/Fonts/arialbd.ttf");
        } else {
            array_add(*paths, "C:/Windows/Fonts/consolab.ttf");
            array_add(*paths, "C:/Windows/Fonts/courbd.ttf");
        }
    }

    return paths;
}

// The heavier face of the font at position `base` in `fonts`, loaded: the upright face of its family nearest
// weight 600 that is at least 600, found among the faces of the font's own file and then `strong_font_files`.
// -1 when the family has none, so a heavier style draws in the regular font instead of a smeared copy.
find_strong_face :: (text: *Text_System, base: int, sans: bool) -> int {
    font := text.fonts[base];

    if !font.face || !font.name.count return -1;

    own, own_ok := font_info(font.name, font.face_index);
    if !own_ok return -1;

    defer free(*own);

    best_path := "";
    best_index := 0;
    best_weight := 0;

    candidates: [..] string;
    candidates.allocator = temp;
    array_add(*candidates, font.name);
    for strong_font_files(sans) array_add(*candidates, it);

    for path: candidates {
        count := ifx path == font.name then own.face_count else 1;

        for face_index: 0..count - 1 {
            info, ok := font_info(path, face_index);
            if !ok continue;

            defer free(*info);

            if info.italic || info.weight < 600 || !same_name(info.family, own.family) continue;

            nearer := abs(info.weight - 600) < abs(best_weight - 600);
            heavier := abs(info.weight - 600) == abs(best_weight - 600) && info.weight > best_weight;

            if best_weight == 0 || nearer || heavier {
                best_path = path;
                best_index = face_index;
                best_weight = info.weight;
            }
        }
    }

    if best_weight == 0 return -1;

    loaded, loaded_ok := load_font(text, best_path, best_index);
    if !loaded_ok return -1;

    return font_index(text, loaded);
}

#scope_module

// `load_system_fonts` for these candidate files: the first sans file that loads, the first
// monospace file that loads, then every fallback that loads. Nothing changes when either of the
// first two is missing.
//
// - text: the text system to fill.
// - sans_paths: candidates for SANS, in order.
// - mono_paths: candidates for MONO, in order.
// - fallback_paths: fonts for glyphs the first two lack; each that loads is added.
load_fonts_from :: (text: *Text_System, sans_paths: [] string, mono_paths: [] string, fallback_paths: [] string) -> string {
    first := text.fonts.count;

    sans: Font_Id;
    found := false;

    for sans_paths {
        sans, found = load_font(text, it);
        if found break;
    }

    if !found return "UI: no sans font found; set JAI_UI_FONT to a .ttf or .ttc file";

    mono: Font_Id;

    found = false;

    for mono_paths {
        mono, found = load_font(text, it);
        if found break;
    }

    if !found {
        release_fonts_from(text, first);

        return "UI: no monospace font found; set JAI_UI_MONO_FONT to a .ttf or .ttc file";
    }

    text.sans = font_index(text, sans);
    text.mono = font_index(text, mono);
    text.sans_strong = find_strong_face(text, text.sans, true);
    text.mono_strong = find_strong_face(text, text.mono, false);
    array_reset(*text.fallbacks);

    for fallback_paths {
        fallback, loaded := load_font(text, it);
        if loaded add_fallback(text, fallback);
    }

    forget_glyphs(text);

    return "";
}

// Frees the fonts in positions `first` and up, leaving the earlier ones. Used to undo a load that
// ended half done, so no default or fallback names them yet.
release_fonts_from :: (text: *Text_System, first: int) {
    while text.fonts.count > first {
        font := text.fonts[text.fonts.count - 1];

        text.fonts.count -= 1;
        clear_runs(text);

        if font.shaper hb_font_destroy(font.shaper);
        if font.face FT_Done_Face(font.face);

        array_free(font.data);
        free(font.name.data);
        free(font);
    }
}

// Forgets every cached glyph and shaped run, when the font a glyph resolves to may have changed.
forget_glyphs :: (text: *Text_System) {
    clear_runs(text);
    table_reset(*text.glyphs);
    table_reset(*text.sdf_glyphs);
    table_reset(*text.metrics);
    table_reset(*text.kerning);
}

// `Font_Id` values below this name a role; the rest name a loaded font by position.
FIRST_LOADED_FONT :: 4;

#scope_export

// The id of the font at `index` in `text.fonts`, for a program that looks through the loaded fonts.
//
// - index: a position in `text.fonts`.
font_id :: (index: int) -> Font_Id {
    return cast(Font_Id) (index + FIRST_LOADED_FONT);
}

// Release every font and the glyph cache.
//
// - text: the text system to release. It is reset to empty.
//
// ```jai
// text: Text_System;
// add_synthetic_font(*text);
// free(*text);
// assert(text.fonts.count == 0);
// ```
free :: (text: *Text_System) {
    release_fonts_from(text, 0);

    if text.library FT_Done_FreeType(text.library);
    if text.shaping hb_buffer_destroy(text.shaping);

    array_free(text.fonts);
    array_free(text.fallbacks);
    deinit(*text.glyphs);
    deinit(*text.sdf_glyphs);
    deinit(*text.metrics);
    deinit(*text.kerning);
    clear_runs(text);
    deinit(*text.runs);
    deinit(*text.sdf_runs);
    array_free(text.atlas.pixels);
    array_free(text.sdf_atlas.pixels);
    text.* = .{};
}

// Set the device scale; glyphs rasterized at another scale stay in the cache under their own size.
//
// - text: the text system to change.
// - scale: device pixels per point. Values under 0.25 are raised to 0.25.
//
// ```jai
// text: Text_System;
// defer free(*text);
// set_scale(*text, 2); // a Retina display
// ```
set_scale :: (text: *Text_System, scale: float) {
    text.scale = max(scale, 0.25);
    clear_runs(text);
    table_reset(*text.metrics);
}

// Ascent, descent and line height of a font at `size` points.
//
// - text: the text system holding the fonts.
// - font: which font to measure.
// - size: the font size in points.
//
// ```jai
// text: Text_System;
// defer free(*text);
// metrics := font_metrics(*text, .SANS, 20);
// assert(metrics.line_height > 0);
// ```
font_metrics :: (text: *Text_System, font_id: Font_Id, size: float) -> Font_Metrics {
    index := font_index(text, font_id);
    pixels := pixel_size(text, size);
    font := text.fonts[index];

    if !font || !font.face {
        scale := size;
        return .{ scale * SYNTHETIC_ASCENT, scale * SYNTHETIC_DESCENT, scale * SYNTHETIC_LINE_HEIGHT };
    }

    key := (cast(u64) index << 40) | (cast(u64) pixels << 24);
    found := table_find_pointer(*text.metrics, key);

    if found return found.*;

    FT_Set_Pixel_Sizes(font.face, 0, cast(FT_UInt) pixels);
    m := font.face.size.metrics;

    result: Font_Metrics;
    result.ascent = ceil(cast(float) m.ascender / 64.0) / text.scale;
    result.descent = ceil(cast(float) -m.descender / 64.0) / text.scale;
    result.line_height = ceil(cast(float) m.height / 64.0) / text.scale;
    table_set(*text.metrics, key, result);

    return result;
}

// The width in points of `string` drawn with `style`, including pair kerning for SANS.
//
// - text: the text system holding the fonts.
// - string_to_measure: the UTF-8 text to measure.
// - style: the font and size to measure with.
//
// ```jai
// text: Text_System;
// defer free(*text);
// assert(text_width(*text, "ten chars!", .{ size = 10 }) == 60);
// ```
text_width :: (text: *Text_System, string_to_measure: string, style: Text_Style) -> float {
    return shaped_run(text, string_to_measure, style).width;
}

// Pair adjustment in points: how much closer the shaper puts `right` after `left`, so that the width of the pair
// is the two advances plus this. A font HarfBuzz reads gives its own kerning (GPOS or `kern`); a bitmap font gives
// FreeType's. MONO, controls, missing glyphs and cross-face fallback pairs return zero. FreeType's results are
// cached by pixel size and Unicode pair; scale conversion happens on every lookup.
//
// ```jai
// text: Text_System;
// defer free(*text);
// assert(pair_kerning(*text, #char "A", #char "V", .{ font = .MONO }) == 0);
// ```
pair_kerning :: (text: *Text_System, left: u32, right: u32, style: Text_Style) -> float {
    if style.font == .MONO || left < 32 || right < 32 return 0;

    index := font_index(text, style.font);
    font := text.fonts[index];

    if !font || !font.face return 0;

    pixels := pixel_size(text, style.size);

    text.kerning_lookups += 1;

    if shapes(font) {
        if FT_Get_Char_Index(font.face, left) == 0 || FT_Get_Char_Index(font.face, right) == 0 return 0;

        first: [4] u8;
        second: [4] u8;
        pair := tprint("%%", utf8_of(left, *first), utf8_of(right, *second));
        both := text_width(text, pair, style);

        return both - glyph_advance(text, left, style) - glyph_advance(text, right, style);
    }

    key := (cast(u64) pixels << 42) | ((cast(u64) left) << 21) | cast(u64) right;
    cached := table_find_pointer(*text.kerning, key);

    if cached return cached.* / text.scale;

    a := FT_Get_Char_Index(font.face, left);
    b := FT_Get_Char_Index(font.face, right);
    adjustment: float = 0.0;

    if a != 0 && b != 0 {
        FT_Set_Pixel_Sizes(font.face, 0, cast(FT_UInt) pixels);
        delta: FT_Vector;
        if FT_Get_Kerning(font.face, a, b, 0, *delta) == 0 adjustment = delta.x / 64.0;
    }

    table_set(*text.kerning, key, adjustment);

    return adjustment / text.scale;
}

// Horizontal advance of one code point in points (a tab is four spaces).
//
// - text: the text system holding the fonts.
// - code: the code point.
// - style: the font and size to measure with.
//
// ```jai
// text: Text_System;
// defer free(*text);
// assert(glyph_advance(*text, #char "a", .{ size = 10 }) == 6);
// ```
glyph_advance :: (text: *Text_System, code: u32, style: Text_Style) -> float {
    if code == #char "\t" return 4 * glyph_advance(text, #char " ", style);

    font := text.fonts[font_index(text, style.font)];

    if !font || !font.face return style.size * SYNTHETIC_ADVANCE;

    // A font HarfBuzz reads measures the character as it shapes it.
    if shapes(font) && code >= 32 {
        bytes: [4] u8;
        return text_width(text, utf8_of(code, *bytes), style);
    }

    glyph := get_glyph(text, code, style.font, style.size);

    return glyph.advance / text.scale;
}

// Caret position in points at a UTF-8 byte boundary of the shaped line: before the character at
// `offset`, which is its right edge in right-to-left text. Use the whole line so a caret before V in
// AV sits where V is drawn, kerned, rather than at the unkerned A advance.
//
// ```jai
// text: Text_System;
// defer free(*text);
// assert(text_offset_x(*text, "abc", 2, .{ size = 10 }) == 12);
// ```
text_offset_x :: (text: *Text_System, line: string, offset: int, style: Text_Style) -> float {
    offset = clamp(offset, 0, line.count);
    run := shaped_run(text, line, style);

    for run.clusters {
        if offset >= it.start && offset < it.end return ifx it.rtl then it.x + it.width else it.x;
    }

    // The end of the text: after the cluster that ends there.
    for run.clusters {
        if it.end == offset return ifx it.rtl then it.x else it.x + it.width;
    }

    return 0;
}

// The byte offset in `string_to_measure` whose caret is nearest to horizontal position `x`: a cluster
// boundary (a grapheme, or the characters a ligature joins), with the caret where `text_offset_x` puts it.
// Right-to-left text starts on the right, and where the direction changes the caret goes to the offset
// shown there.
//
// - text: the text system holding the fonts.
// - string_to_measure: the UTF-8 text.
// - style: the font and size the text is drawn with.
// - x: the position in points from the left of the text. Left of the text gives the offset there.
//
// ```jai
// text: Text_System;
// defer free(*text);
// index := index_at_x(*text, "abcdef", .{ size = 10 }, 13); // x = 13 falls in the third character
// assert(index == 2);
// ```
index_at_x :: (text: *Text_System, string_to_measure: string, style: Text_Style, x: float) -> int {
    run := shaped_run(text, string_to_measure, style);
    best := 0;
    best_distance := FLOAT_MAX;

    // A caret before a cluster is at its leading edge, and every offset but the end starts a cluster.
    consider :: (candidate: int, place: float) #expand {
        distance := abs(place - `x);

        if distance < `best_distance {
            `best = candidate;
            `best_distance = distance;
        }
    }

    for run.clusters {
        consider(it.start, ifx it.rtl then it.x + it.width else it.x);
        if it.end == string_to_measure.count consider(it.end, ifx it.rtl then it.x else it.x + it.width);
    }

    return best;
}

// Where the caret goes from byte `offset` of a shaped line when it moves one place left (`direction` -1)
// or right (1) on the screen. In right-to-left text, left is forward. Offsets that put the caret at the
// same place, as where the direction changes, count as one. False, with `offset`, at that edge of the line.
//
// - text: the text system holding the fonts.
// - line: one line of UTF-8 text.
// - offset: the caret's byte offset.
// - style: the font and size the line is drawn with.
// - direction: -1 for left, 1 for right.
//
// ```jai
// text: Text_System;
// defer free(*text);
// offset, moved := caret_step(*text, "abc", 1, .{ size = 10 }, 1);
// assert(offset == 2 && moved);
// ```
caret_step :: (text: *Text_System, line: string, offset: int, style: Text_Style, direction: int) -> offset: int, moved: bool {
    offset = clamp(offset, 0, line.count);
    run := shaped_run(text, line, style);
    here := text_offset_x(text, line, offset, style);
    best := offset;
    best_x := 0.0;
    found := false;

    // The nearest caret place on that side. A caret before a cluster is at its leading edge (as
    // `text_offset_x` puts it), and every offset but the line's end starts a cluster.
    consider :: (candidate: int, x: float) #expand {
        ahead := (x - `here) * `direction;

        if ahead > CARET_SAME_PLACE && (!`found || ahead < (`best_x - `here) * `direction) {
            `best = candidate;
            `best_x = x;
            `found = true;
        }
    }

    for run.clusters {
        consider(it.start, ifx it.rtl then it.x + it.width else it.x);
        if it.end == line.count consider(it.end, ifx it.rtl then it.x else it.x + it.width);
    }

    return best, found;
}

// One visible stretch of a line, from `x` to `x + width` in points.
Text_Extent :: struct {
    x: float;
    width: float;
}

// Where bytes `start` to `end` of a shaped line show, appended to `extents` left to right: one stretch
// in text of one direction, more where the range crosses a change of direction. A ligature that is only
// partly in the range counts whole. Draw a selection or a highlight as one rectangle per stretch.
//
// - text: the text system holding the fonts.
// - line: one line of UTF-8 text.
// - start, end: the byte range.
// - style: the font and size the line is drawn with.
// - extents: where the stretches go.
//
// ```jai
// text: Text_System;
// defer free(*text);
// extents: [..] Text_Extent;
// defer array_free(extents);
// range_extents(*text, "abcd", 1, 3, .{ size = 10 }, *extents);
// assert(extents.count == 1 && extents[0].x == 6 && extents[0].width == 12);
// ```
range_extents :: (text: *Text_System, line: string, start: int, end: int, style: Text_Style, extents: *[..] Text_Extent) {
    if end <= start return;

    run := shaped_run(text, line, style);
    first := extents.count;

    for run.clusters {
        if it.end <= start || it.start >= end continue;

        last := ifx extents.count > first then *extents.*[extents.count - 1] else null;

        if last && abs(last.x + last.width - it.x) <= CARET_SAME_PLACE {
            last.width += it.width;
        } else {
            array_add(extents, .{ it.x, it.width });
        }
    }
}

#scope_module

// Caret places closer than this, in points, are the same place.
CARET_SAME_PLACE :: 0.01;

// `code` in UTF-8, in `bytes`.
utf8_of :: (code: u32, bytes: *[4] u8) -> string {
    if code < 0x80 {
        bytes.*[0] = cast(u8) code;
        return .{ 1, bytes.data };
    }

    if code < 0x800 {
        bytes.*[0] = cast(u8) (0xC0 | (code >> 6));
        bytes.*[1] = cast(u8) (0x80 | (code & 0x3F));
        return .{ 2, bytes.data };
    }

    if code < 0x10000 {
        bytes.*[0] = cast(u8) (0xE0 | (code >> 12));
        bytes.*[1] = cast(u8) (0x80 | ((code >> 6) & 0x3F));
        bytes.*[2] = cast(u8) (0x80 | (code & 0x3F));
        return .{ 3, bytes.data };
    }

    bytes.*[0] = cast(u8) (0xF0 | (code >> 18));
    bytes.*[1] = cast(u8) (0x80 | ((code >> 12) & 0x3F));
    bytes.*[2] = cast(u8) (0x80 | ((code >> 6) & 0x3F));
    bytes.*[3] = cast(u8) (0x80 | (code & 0x3F));

    return .{ 4, bytes.data };
}

// The glyph for `code` in a font at `size` points, rasterized into the atlas on first use.
// Falls back through the fallback fonts when the font has no glyph for it.
//
// - text: the text system holding the fonts and atlas.
// - code: the code point.
// - font: which font to prefer.
// - size: the font size in points.
get_glyph :: (text: *Text_System, code: u32, font: Font_Id, size: float) -> Glyph {
    text.glyph_lookups += 1;

    index := font_index(text, font);
    pixels := pixel_size(text, size);

    key := (cast(u64) index << 40) | (cast(u64) pixels << 24) | code;
    found := table_find_pointer(*text.glyphs, key);

    if found return found.*;

    glyph := rasterize(text, code, index, pixels);

    table_set(*text.glyphs, key, glyph);

    return glyph;
}

// The glyph with index `glyph_index` in the font at position `index`, as a shaper names it, rasterized
// on first use. It shares the cache with `get_glyph`, under keys with the top bit set.
get_glyph_by_index :: (text: *Text_System, index: int, glyph_index: u32, pixels: int) -> Glyph {
    text.glyph_lookups += 1;

    key := (cast(u64) 1 << 63) | (cast(u64) index << 40) | (cast(u64) pixels << 24) | glyph_index;
    found := table_find_pointer(*text.glyphs, key);

    if found return found.*;

    glyph := rasterize_index(text, index, glyph_index, pixels);

    table_set(*text.glyphs, key, glyph);

    return glyph;
}

#scope_export

// `glyph` drawn `phase / SUBPIXEL_PHASES` of a pixel to the right of the pixel it is placed on, rasterized on first use.
// Phase 0 is `glyph` itself.
//
// - text: the text system holding the fonts and atlas.
// - glyph: a glyph of a shaped run.
// - phase: 0 to `SUBPIXEL_PHASES` - 1.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
// assert(load_system_fonts(*text) == "");
// run := shaped_run(*text, "a", .{ size = 12 });
// half := glyph_at_phase(*text, run.glyphs[0].glyph, 2); // the "a" half a pixel to the right
// assert(half.visible);
// ```
glyph_at_phase :: (text: *Text_System, glyph: Glyph, phase: int) -> Glyph {
    if phase <= 0 || !glyph.visible return glyph;

    assert(phase < SUBPIXEL_PHASES, "glyph_at_phase: phase % is not below %", phase, SUBPIXEL_PHASES);

    key := (cast(u64) 1 << 63) | (cast(u64) glyph.font << 40) | (cast(u64) glyph.pixels << 24) | (cast(u64) phase << 21) | glyph.index;
    found := table_find_pointer(*text.glyphs, key);

    if found return found.*;

    shifted := rasterize_index(text, glyph.font, glyph.index, glyph.pixels, phase);

    // A full atlas gives an empty glyph that the next frame retries; do not keep it.
    if !text.atlas.full table_set(*text.glyphs, key, shifted);

    return shifted;
}

// Forget the cached glyphs and clear the atlases that ran out of room (the coverage atlas and the SDF
// atlas). Called at the start of a frame. Returns whether either was cleared.
//
// - text: the text system whose atlases to check.
reset_atlas_if_full :: (text: *Text_System) -> bool {
    cleared := false;

    if text.atlas.full {
        table_reset(*text.glyphs);
        clear_atlas(*text.atlas);
        cleared = true;
    }

    if text.sdf_atlas.full {
        table_reset(*text.sdf_glyphs);
        clear_atlas(*text.sdf_atlas);
        cleared = true;
    }

    if cleared clear_runs(text);

    return cleared;
}

#scope_module

clear_atlas :: (atlas: *Atlas) {
    array_reset(*atlas.pixels);
    atlas.pen_x = 0;
    atlas.pen_y = 0;
    atlas.row_height = 0;
    atlas.full = false;
    atlas.version += 1;
}

// The position in `fonts` that `font` names. SANS and MONO fall back to each other, and with no font
// loaded at all the system gets a synthetic one so every call works. An id past the loaded fonts is a
// bug (it came from another text system, or the font was never loaded), so it stops with a message.
font_index :: (text: *Text_System, font: Font_Id) -> int {
    if cast(int) font < FIRST_LOADED_FONT {
        mono := font == .MONO || font == .MONO_SEMIBOLD;
        index := ifx mono && text.mono >= 0 then text.mono else text.sans;

        if index < 0 index = text.mono;

        if index < 0 {
            add_synthetic_font(text);
            index = text.sans;
        }

        if font == .SANS_SEMIBOLD && text.sans_strong >= 0 return text.sans_strong;
        if font == .MONO_SEMIBOLD && text.mono_strong >= 0 return text.mono_strong;

        return index;
    }

    index := cast(int) font - FIRST_LOADED_FONT;

    assert(index < text.fonts.count, "Font_Id % names no font: this text system has % fonts", cast(int) font, text.fonts.count);

    return index;
}

// The largest size in pixels a font is set to: FreeType's limit, and what the glyph caches' keys hold.
PIXEL_SIZE_MAX :: 65535;

// `size` points in device pixels, from 1 to `PIXEL_SIZE_MAX`; a size that is no number is 1.
pixel_size :: (text: *Text_System, size: float) -> int {
    pixels := round_to_whole(size * text.scale);

    // Compared before the cast, which not every float survives.
    if pixels >= PIXEL_SIZE_MAX return PIXEL_SIZE_MAX;
    if pixels >= 1 return cast(int) pixels;

    return 1;
}

// The font that supplies the glyph for `code` and its glyph index there: the requested font, then the
// default font, then each fallback, then the requested font's `.notdef` glyph (index 0) when none has it. A font without a face
// has no glyphs at all.
find_glyph :: (text: *Text_System, code: u32, primary: int) -> int, FT_UInt {
    font := text.fonts[primary];

    if font.face {
        index := FT_Get_Char_Index(font.face, code);
        if index != 0 return primary, index;
    }

    if text.sans >= 0 && text.sans != primary && text.fonts[text.sans].face {
        index := FT_Get_Char_Index(text.fonts[text.sans].face, code);
        if index != 0 return text.sans, index;
    }

    for candidate: text.fallbacks {
        font = text.fonts[candidate];
        if candidate == primary || !font.face continue;

        index := FT_Get_Char_Index(font.face, code);
        if index != 0 return candidate, index;
    }

    return primary, 0;
}

// Copies `bitmap` into the next free place of `atlas` and returns the place. Fills the atlas row by
// row; when it has no room it is marked `full` and the result is false. A bitmap larger than the atlas
// is refused without marking it, since clearing would not make room.
atlas_add :: (atlas: *Atlas, bitmap: FT_Bitmap) -> x: int, y: int, ok: bool {
    width := cast(int) bitmap.width;
    height := cast(int) bitmap.rows;

    if width + 1 > atlas.width || height + 1 > atlas.height return 0, 0, false;

    if atlas.pen_x + width + 1 > atlas.width {
        atlas.pen_x = 0;
        atlas.pen_y += atlas.row_height + 1;
        atlas.row_height = 0;
    }

    if atlas.pen_y + height + 1 > atlas.height {
        atlas.full = true;
        return 0, 0, false;
    }

    if atlas.pixels.count == 0 {
        array_resize(*atlas.pixels, atlas.width * atlas.height);
        memset(atlas.pixels.data, 0, atlas.pixels.count);
    }

    // A bitmap strike (a BDF font, or a TrueType font's embedded bitmaps) comes one bit per pixel, the
    // left-most pixel in the high bit; it becomes full or no coverage. Every other glyph is a byte a pixel.
    mono := bitmap.pixel_mode == xx FT_Pixel_Mode.MONO;

    for row: 0..height - 1 {
        source := bitmap.buffer + row * bitmap.pitch;
        destination := atlas.pixels.data + (atlas.pen_y + row) * atlas.width + atlas.pen_x;

        if mono {
            for column: 0..width - 1 {
                bit := (source[column / 8] >> (7 - column % 8)) & 1;
                destination[column] = ifx bit then 255 else 0;
            }
        } else {
            memcpy(destination, source, width);
        }
    }

    x := atlas.pen_x;
    y := atlas.pen_y;

    atlas.pen_x += width + 1;
    atlas.row_height = max(atlas.row_height, height);
    atlas.version += 1;

    return x, y, true;
}

rasterize :: (text: *Text_System, code: u32, primary: int, pixels: int) -> Glyph {
    chosen, face_index := find_glyph(text, code, primary);
    return rasterize_index(text, chosen, face_index, pixels);
}

// The glyph with index `face_index` in font `chosen`, rasterized into the atlas, shifted right by
// `phase / SUBPIXEL_PHASES` of a pixel.
//
// Hinting is light: it fits the outline to the pixel rows and leaves it alone across, so a glyph keeps the
// width the shaper measured and the shifted copies of it stay even.
rasterize_index :: (text: *Text_System, chosen: int, face_index: FT_UInt, pixels: int, phase: int = 0) -> Glyph {
    glyph: Glyph;
    font := text.fonts[chosen];

    glyph.font = chosen;
    glyph.index = face_index;
    glyph.pixels = pixels;

    if !font.face return glyph;

    FT_Set_Pixel_Sizes(font.face, 0, cast(FT_UInt) pixels);

    shift := FT_Vector.{ x = cast(FT_Pos) (phase * 64 / SUBPIXEL_PHASES), y = 0 };

    if phase != 0 FT_Set_Transform(font.face, null, *shift);

    loaded := FT_Load_Glyph(font.face, face_index, FT_LOAD_TARGET_LIGHT);

    if phase != 0 FT_Set_Transform(font.face, null, null);

    if loaded != 0 return glyph;

    slot := font.face.glyph;

    glyph.advance = round_to_whole(cast(float) slot.advance.x / 64.0);

    atlas := *text.atlas;

    // One the atlas can never hold is not rendered: FreeType would first fill a bitmap of up to 65535 pixels a
    // side, gigabytes of it, only for `atlas_add` to refuse it.
    if slot.metrics.width >= cast(FT_Pos) (atlas.width * 64) || slot.metrics.height >= cast(FT_Pos) (atlas.height * 64) {
        if !text.oversized_glyph_logged log_error("Extensions/Font: a glyph at % pixels is larger than the % by % glyph atlas; it is measured but not drawn", pixels, atlas.width, atlas.height);
        text.oversized_glyph_logged = true;

        return glyph;
    }

    if FT_Render_Glyph(slot, FT_Render_Mode.NORMAL) != 0 return glyph;

    bitmap := slot.bitmap;
    if bitmap.width == 0 || bitmap.rows == 0 return glyph;

    x, y, ok := atlas_add(atlas, bitmap);

    if !ok return glyph;

    glyph.left = cast(float) slot.bitmap_left;
    glyph.top = cast(float) slot.bitmap_top;
    glyph.width = cast(float) bitmap.width;
    glyph.height = cast(float) bitmap.rows;
    glyph.u0 = cast(float) x / atlas.width;
    glyph.v0 = cast(float) y / atlas.height;
    glyph.u1 = cast(float) (x + cast(int) bitmap.width) / atlas.width;
    glyph.v1 = cast(float) (y + cast(int) bitmap.rows) / atlas.height;
    glyph.visible = true;

    return glyph;
}

#scope_export

// A glyph as a signed distance field in the SDF atlas. Every length is in ems (a fraction of the font
// size), so one glyph serves every draw size: at font size `s`, draw a quad `width * s` by `height * s`
// whose left edge is `left * s` right of the pen and whose top is `top * s` above the baseline, and
// advance the pen by `advance * s`.
//
// A texel `t` in 0..1 is a distance of `(t * 255 - 128) / 127 * spread` ems from the outline: above 0
// inside the glyph, 0 on the outline, below 0 outside. Sample the atlas with bilinear filtering and
// draw where the distance is above 0 (smooth the edge over about a pixel).
Sdf_Glyph :: struct {
    advance: float;
    left: float;
    top: float;
    width: float;
    height: float;
    spread: float; // the distance a texel can hold, in either direction
    u0: float;
    v0: float;
    u1: float;
    v1: float;
    visible: bool; // false: nothing to draw (a space)
}

// The size in pixels at which SDF glyphs are made. Larger sizes cost atlas room, smaller ones soften corners.
SDF_PIXELS :: 48;

// The distance in pixels a SDF glyph stores around its outline.
SDF_SPREAD_PIXELS :: 8;

// The SDF atlas's width and height in texels, so a renderer can make its texture before any glyph.
SDF_ATLAS_SIZE :: 2048;

#scope_export

// The signed distance field of the glyph for `code`, rasterized into the SDF atlas on first use. The
// glyph is the font's own, else the first fallback font's that has it, else the font's `.notdef` glyph,
// so a missing glyph is never an error. Independent of `scale` and of the draw size.
//
// - text: the text system holding the fonts and the SDF atlas.
// - code: the code point.
// - font: which font to prefer.
//
// ```jai,no_run
// text: Text_System;
// defer free(*text);
//
// glyph := get_sdf_glyph(*text, #char "A", .SANS);
// size := 32.0;
// quad_width := glyph.width * size; // the quad to draw with the atlas from `sdf_atlas_image`
// ```
get_sdf_glyph :: (text: *Text_System, code: u32, font: Font_Id = .SANS) -> Sdf_Glyph {
    index := font_index(text, font);
    key := (cast(u64) index << 32) | code;
    found := table_find_pointer(*text.sdf_glyphs, key);

    if found return found.*;

    // By the glyph's number in the font that has it, so a shaped run's copy of the glyph is this one.
    chosen, face_index := find_glyph(text, code, index);
    glyph := get_sdf_glyph_by_index(text, face_index, font_id(chosen));

    // A full atlas gives an empty glyph that the next frame retries; do not keep it.
    if !text.sdf_atlas.full table_set(*text.sdf_glyphs, key, glyph);

    return glyph;
}

// The SDF atlas: one byte per texel, `width` by `height`, row by row. `version` changes whenever the pixels
// do, so upload the texture again when it differs from the last one seen. The pixels are empty until a
// glyph is added, and are valid until the next call that adds a glyph.
//
// ```jai
// text: Text_System;
// defer free(*text);
//
// pixels, width, height, version := sdf_atlas_image(*text);
// assert(pixels.count == 0 && version == 0 && width == height);
// ```
sdf_atlas_image :: (text: *Text_System) -> pixels: [] u8, width: int, height: int, version: int {
    atlas := *text.sdf_atlas;

    return .{ atlas.pixels.count, atlas.pixels.data }, atlas.width, atlas.height, atlas.version;
}

#scope_module

// The SDF glyph `face_index` of the font at position `chosen`, by its number in the font, as a shaper names it.
rasterize_sdf_index :: (text: *Text_System, chosen: int, face_index: FT_UInt) -> Sdf_Glyph {
    glyph: Sdf_Glyph;
    font := text.fonts[chosen];

    if !font.face {
        glyph.advance = SYNTHETIC_ADVANCE;
        return glyph;
    }

    FT_Set_Pixel_Sizes(font.face, 0, SDF_PIXELS);

    if FT_Load_Glyph(font.face, face_index, FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP) != 0 return glyph;

    slot := font.face.glyph;

    glyph.advance = cast(float) slot.advance.x / 64.0 / SDF_PIXELS;

    if FT_Render_Glyph(slot, FT_Render_Mode.SDF) != 0 return glyph;

    bitmap := slot.bitmap;
    if bitmap.width == 0 || bitmap.rows == 0 return glyph;

    atlas := *text.sdf_atlas;
    x, y, ok := atlas_add(atlas, bitmap);

    if !ok return glyph;

    glyph.left = cast(float) slot.bitmap_left / SDF_PIXELS;
    glyph.top = cast(float) slot.bitmap_top / SDF_PIXELS;
    glyph.width = cast(float) bitmap.width / SDF_PIXELS;
    glyph.height = cast(float) bitmap.rows / SDF_PIXELS;
    glyph.spread = cast(float) SDF_SPREAD_PIXELS / SDF_PIXELS;
    glyph.u0 = cast(float) x / atlas.width;
    glyph.v0 = cast(float) y / atlas.height;
    glyph.u1 = cast(float) (x + cast(int) bitmap.width) / atlas.width;
    glyph.v1 = cast(float) (y + cast(int) bitmap.rows) / atlas.height;
    glyph.visible = true;

    return glyph;
}

// `value` rounded to the nearest whole number (halves go up).
round_to_whole :: (value: float) -> float {
    return floor(value + 0.5);
}

// Metrics of a font without a face, as fractions of the size.
SYNTHETIC_ASCENT :: 0.8;
SYNTHETIC_DESCENT :: 0.2;
SYNTHETIC_ADVANCE :: 0.6;
SYNTHETIC_LINE_HEIGHT :: 1.25;

#scope_export

// One visible glyph of a `Shaped_Run`.
Shaped_Glyph :: struct {
    x: float; // from the start of the string, in points
    y: float; // up from the baseline, in points: where a shaper lifts a mark
    cluster: int; // the position in the run's `clusters` of the text it draws
    glyph: Glyph;
}

// Where the text from byte `start` to byte `end` of a `Shaped_Run` shows: from `x` to `x + width`, in
// points (in ems in an `Sdf_Run`). `rtl` says it reads right to left, so its start is on the right. Carets and hit tests use these.
Text_Cluster :: struct {
    start: int;
    end: int;
    x: float;
    width: float;
    rtl: bool;
}

// A string laid out once: where each visible glyph goes and how wide the whole is. Measuring a node
// and drawing it both read one, so each glyph is looked up once per string, not once per use.
//
// With a font file, the string is shaped: split into paragraphs and runs of one direction (UAX #9),
// each run split where a fallback font must supply the glyphs, and each piece shaped by HarfBuzz, so
// ligatures, marks and right-to-left scripts come out as the font means them. The glyphs and clusters
// are in the order they show, left to right.
Shaped_Run :: struct {
    text: string; // a copy; the run is looked up by a hash of it
    font: Font_Id;
    size: float;
    width: float; // as `text_width` measures it
    drawn: float; // how far drawing moves the pen
    glyphs: [..] Shaped_Glyph;
    clusters: [..] Text_Cluster;
}

#scope_module

TEXT_RUNS_MAX :: 32768; // runs kept; the cache starts over when it is full
TEXT_RUN_BYTES_MAX :: 256; // longer strings are shaped for one use and not kept

#scope_export

// The run for `string` in `style`: from the cache, or shaped now. A string too long to keep gets a
// run in temporary storage. The run is good until the cache is next cleared, so use it at once.
shaped_run :: (text: *Text_System, string_to_shape: string, style: Text_Style) -> *Shaped_Run {
    keep := string_to_shape.count <= TEXT_RUN_BYTES_MAX;
    key: u64;

    if keep {
        key = run_key(string_to_shape, style);
        found := table_find_pointer(*text.runs, key);

        if found {
            run := found.*;
            if run.text == string_to_shape && run.font == style.font && run.size == style.size return run;
        }
    }

    run: *Shaped_Run;

    if keep {
        if !text.run_allocator.proc text.run_allocator = context.allocator;

        // One block holds the run and its copy of the text.
        run = cast(*Shaped_Run) alloc(size_of(Shaped_Run) + string_to_shape.count, text.run_allocator);
        Initialize(run);
        run.glyphs.allocator = text.run_allocator;
        run.clusters.allocator = text.run_allocator;

        copy := cast(*u8) (run + 1);

        memcpy(copy, string_to_shape.data, string_to_shape.count);
        run.text = .{ string_to_shape.count, copy };
    } else {
        run = cast(*Shaped_Run) alloc(size_of(Shaped_Run), temp);
        Initialize(run);
        run.glyphs.allocator = temp;
        run.clusters.allocator = temp;
        run.text = string_to_shape;
    }

    run.font = style.font;
    run.size = style.size;
    text.runs_shaped += 1;
    shape(text, run, string_to_shape, style);

    if keep {
        old := table_find_pointer(*text.runs, key);
        if old free_run(text, old.*);
        else if text.runs.count >= TEXT_RUNS_MAX {
            clear_runs(text);
        }

        table_set(*text.runs, key, run);
    }

    return run;
} @jailint_allow(float_equality) // a run belongs to exactly the size it was shaped at

#scope_module

shape :: (text: *Text_System, run: *Shaped_Run, string_to_shape: string, style: Text_Style) {
    index := font_index(text, style.font);
    font := text.fonts[index];

    if shapes(font) && shape_text(text, run, string_to_shape, style, index) return;
    shape_code_points(text, run, string_to_shape, style);
}

// Lays out one glyph per code point, with the font's pair kerning: for fonts without a face, and for
// text that is not valid UTF-8, which a shaper cannot read.
shape_code_points :: (text: *Text_System, run: *Shaped_Run, string_to_shape: string, style: Text_Style) {
    pen := 0.0;
    total := 0.0;
    previous: u32;
    i := 0;

    font := text.fonts[font_index(text, style.font)];
    real := font && font.face;

    while i < string_to_shape.count {
        next, error := next_grapheme(string_to_shape, i);
        // The renderer replaces malformed bytes, so a cluster must still cover them.
        if error.kind != .NONE next = max(i + 1, next);

        cluster := Text_Cluster.{ start = i, end = next };
        first := true;

        while i < next {
            code, size := decode_at(string_to_shape, i);

            i += size;

            kern := pair_kerning(text, previous, code, style);

            previous = code;

            pen += kern;
            total += kern;

            if first cluster.x = pen;

            first = false;

            if code == #char "\t" {
                tab := 4 * glyph_advance(text, #char " ", style);
                pen += tab;
                total += tab;
                continue;
            }

            if code < 32 {
                total += glyph_advance(text, code, style);
                continue;
            }

            glyph := get_glyph(text, code, style.font, style.size);
            advance := ifx real then glyph.advance / text.scale else style.size * SYNTHETIC_ADVANCE;

            total += advance;

            // The cluster is added once its characters are read.
            if glyph.visible array_add(*run.glyphs, .{ x = pen, cluster = run.clusters.count, glyph = glyph });

            pen += advance;
        }

        cluster.width = pen - cluster.x;
        array_add(*run.clusters, cluster);
    }

    run.width = total;
    run.drawn = pen;
}

// What a piece of a direction run is: text one font shapes, a tab, or a control character.
Piece_Kind :: enum u8 {
    TEXT;
    TAB;
    CONTROL;
}

// A stretch of a direction run that is shaped as one: bytes `start` to `end`, and for text, the
// position in `fonts` of the font that has its glyphs.
Shaping_Piece :: struct {
    kind: Piece_Kind;
    start: int;
    end: int;
    font: int;
}

// Shapes `string_to_shape` with HarfBuzz in the font at position `primary`. False, with nothing laid
// out, when the text is not valid UTF-8.
shape_text :: (text: *Text_System, run: *Shaped_Run, string_to_shape: string, style: Text_Style, primary: int) -> bool {
    levels, error := Unicode_Text.bidi_levels(string_to_shape, .AUTO);

    defer Unicode_Text.free(*levels);
    if error.kind != .NONE return false;

    lines: [..] Unicode_Text.Bidi_Run;
    lines.allocator = temp;

    for levels.paragraphs Unicode_Text.bidi_runs(levels, it.start, it.end, *lines);

    if !text.shaping text.shaping = hb_buffer_create();

    pixels := pixel_size(text, style.size);
    pen := 0.0;
    controls := 0.0;

    for line: lines {
        pieces := split_into_pieces(text, string_to_shape, line.start, line.end, primary);
        rtl := (line.level & 1) != 0;

        for 0..pieces.count - 1 {
            piece := pieces[ifx rtl then pieces.count - 1 - it else it];
            cluster := Text_Cluster.{ start = piece.start, end = piece.end, x = pen, rtl = rtl };

            if piece.kind == .TAB {
                pen += (piece.end - piece.start) * 4 * glyph_advance(text, #char " ", style);
            } else if piece.kind == .CONTROL {
                controls += glyph_advance(text, decode_at(string_to_shape, piece.start), style);
            } else {
                pen = shape_piece(text, run, string_to_shape, piece, rtl, pixels, pen);
                continue;
            }

            cluster.width = pen - cluster.x;
            array_add(*run.clusters, cluster);
        }
    }

    run.width = pen + controls;
    run.drawn = pen;

    return true;
}

// Splits bytes `start` to `end` into tabs, control characters, and text that one font shapes: the
// font of the text before, while it has the character's glyph, else the first of the primary font and
// the default font and the fallbacks that has it.
split_into_pieces :: (text: *Text_System, s: string, start: int, end: int, primary: int) -> [..] Shaping_Piece {
    pieces: [..] Shaping_Piece;
    pieces.allocator = temp;
    i := start;

    while i < end {
        code, size := decode_at(s, i);
        kind := ifx code == #char "\t" then Piece_Kind.TAB else ifx code < 32 then Piece_Kind.CONTROL else .TEXT;
        last := ifx pieces.count then *pieces[pieces.count - 1] else null;

        if kind == .TEXT {
            if !last || last.kind != .TEXT || !has_glyph(text, last.font, code) {
                font := font_with_glyph(text, code, primary);
                if !last || last.kind != .TEXT || last.font != font array_add(*pieces, .{ .TEXT, i, i, font });
            }
        } else if kind == .CONTROL || !last || last.kind != .TAB {
            array_add(*pieces, .{ kind, i, i, primary });
        }

        i += size;
        pieces[pieces.count - 1].end = i;
    }

    return pieces;
}

has_glyph :: (text: *Text_System, index: int, code: u32) -> bool {
    font := text.fonts[index];
    if !shapes(font) return false;

    glyph: hb_codepoint_t;
    return hb_font_get_nominal_glyph(shaper_of(font), code, *glyph) != 0;
}

// The font that has a glyph for `code`: the primary font, then the default font, then each fallback,
// else the primary font, which draws its `.notdef` glyph.
font_with_glyph :: (text: *Text_System, code: u32, primary: int) -> int {
    if has_glyph(text, primary, code) return primary;
    if text.sans >= 0 && text.sans != primary && has_glyph(text, text.sans, code) return text.sans;

    for text.fallbacks {
        if it != primary && has_glyph(text, it, code) return it;
    }

    return primary;
}

// Whether HarfBuzz reads `font`: an OpenType or TrueType font does, a bitmap font (BDF, PCF) does not.
shapes :: (font: *Font) -> bool {
    return font.face && hb_face_get_glyph_count(hb_font_get_face(shaper_of(font))) > 0;
}

// The HarfBuzz font of `font`, made from the same bytes FreeType reads.
shaper_of :: (font: *Font) -> *hb_font_t {
    if !font.shaper {
        blob := hb_blob_create(font.data.data, cast(u32) font.data.count, .HB_MEMORY_MODE_READONLY, null, null);
        face := hb_face_create(blob, cast(u32) font.face_index);

        font.shaper = hb_font_create(face);
        hb_face_destroy(face);
        hb_blob_destroy(blob);
    }

    return font.shaper;
}

// Shapes one piece with HarfBuzz from `pen`, adding its glyphs and clusters to `run`, and returns the
// pen after it.
shape_piece :: (text: *Text_System, run: *Shaped_Run, s: string, piece: Shaping_Piece, rtl: bool, pixels: int, pen: float) -> float {
    font := text.fonts[piece.font];
    shaper := shaper_of(font);
    buffer := text.shaping;
    to_points := 1.0 / (64.0 * text.scale);

    // Positions come in 64ths of a device pixel.
    hb_font_set_scale(shaper, cast(s32) (pixels * 64), cast(s32) (pixels * 64));
    hb_buffer_clear_contents(buffer);
    hb_buffer_add_utf8(buffer, s.data, cast(s32) s.count, cast(u32) piece.start, cast(s32) (piece.end - piece.start));
    hb_buffer_set_direction(buffer, ifx rtl then hb_direction_t.RTL else .LTR);
    hb_buffer_guess_segment_properties(buffer);
    hb_shape(shaper, buffer, null, 0);

    count: u32;
    infos := hb_buffer_get_glyph_infos(buffer, *count);
    positions := hb_buffer_get_glyph_positions(buffer, *count);
    first_cluster := run.clusters.count;

    for 0..cast(int) count - 1 {
        info := infos[it];
        position := positions[it];
        glyph := get_glyph_by_index(text, piece.font, info.codepoint, pixels);
        x := pen + position.x_offset * to_points;
        y := position.y_offset * to_points;
        advance := position.x_advance * to_points;

        // Glyphs of one cluster are next to each other: they widen one cluster.
        start := cast(int) info.cluster;
        last := ifx run.clusters.count > first_cluster then *run.clusters[run.clusters.count - 1] else null;

        if last && last.start == start {
            last.width += advance;
        } else {
            array_add(*run.clusters, .{ start = start, x = pen, width = advance, rtl = rtl });
        }

        if glyph.visible array_add(*run.glyphs, .{ x = x, y = y, cluster = run.clusters.count - 1, glyph = glyph });

        pen += advance;
    }

    end_clusters(array_view(run.clusters, first_cluster, run.clusters.count - first_cluster), rtl, piece.end);

    return pen;
}

// Ends each cluster of one piece where the next one in the text starts, or at `end`. The clusters are in
// the order they show, so their starts only rise, or in right-to-left text only fall.
end_clusters :: (clusters: [] Text_Cluster, rtl: bool, end: int) {
    next := end;

    for 0..clusters.count - 1 {
        cluster := *clusters[ifx rtl then it else clusters.count - 1 - it];

        cluster.end = next;
        next = cluster.start;
    }
}

run_key :: (s: string, style: Text_Style) -> u64 {
    hash: u64 = 14695981039346656037;

    for 0..s.count - 1 {
        hash = (hash ^ s.data[it]) * 1099511628211;
    }

    hash = (hash ^ cast(u64) style.font) * 1099511628211;
    size := style.size;

    hash = (hash ^ cast(u64) (cast(*u32) *size).*) * 1099511628211;

    return hash;
}

free_run :: (text: *Text_System, run: *Shaped_Run) {
    array_free(run.glyphs);
    array_free(run.clusters);
    free(run, text.run_allocator);
}

// Forget every shaped run. Called when something a run depends on changes: the fonts, the scale or
// the glyph atlas.
clear_runs :: (text: *Text_System) {
    for text.runs free_run(text, it);
    table_reset(*text.runs);

    for text.sdf_runs free_sdf_run(text, it);
    table_reset(*text.sdf_runs);
}

#scope_export

// Width of `string_to_measure` in points, from the cache of shaped runs: the same number as
// `text_width`, looked up once per string, font and size instead of per glyph.
//
// ```jai
// text: Text_System;
// defer free(*text);
// style := Text_Style.{ size = 10 };
// assert(shaped_width(*text, "abcde", style) == text_width(*text, "abcde", style));
// ```
shaped_width :: (text: *Text_System, string_to_measure: string, style: Text_Style) -> float {
    return shaped_run(text, string_to_measure, style).width;
}
