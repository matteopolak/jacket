// Fonts, glyph rasterizing (FreeType), the glyph atlas and text measuring.
//
// Sizes are logical points. Glyphs are rasterized at `size * scale` pixels so text is sharp on a
// high-density display, and measured back in points. A font without a face (`face == null`) has
// synthetic fixed metrics: layout and tests work without any font file or native library.

// Names a font in a `Text_System`. `.SANS` and `.MONO` are the default interface and code fonts, which
// `load_system_fonts` fills; every other value comes from `load_font` or `load_font_data`. An id
// belongs to the text system that made it.
//
// ```jai
// style := Text_Style.{ font = .MONO, size = 14 };
// assert(style.font == .MONO);
// ```
Font_Id :: enum u32 {
    SANS; // the interface font
    MONO; // the code font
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
    data: [..] u8; // the file, which FreeType reads from for the face's lifetime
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
}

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
    fallbacks: [..] int; // positions in `fonts` searched, in order, for a glyph the font lacks
    glyphs: Table(u64, Glyph);
    metrics: Table(u64, Font_Metrics);
    kerning: Table(u64, float); // pair adjustments in device pixels
    atlas: Atlas;
    sdf_glyphs: Table(u64, Sdf_Glyph);
    sdf_atlas: Atlas = .{ width = SDF_ATLAS_SIZE, height = SDF_ATLAS_SIZE }; // for `get_sdf_glyph`
    scale: float = 1; // device pixels per point
    runs: Table(u64, *Shaped_Run); // strings already shaped, by font, size and text
    run_allocator: Allocator; // where shaped runs are made; set before the first run, or `context.allocator` is used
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
// - face_index: which face of a `.ttc` collection.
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

    if role == .SANS text.sans = index;
    else text.mono = index;

    forget_glyphs(text);
}

// Search `font` for glyphs that the requested font lacks, after the fallbacks added before it. A glyph
// that no font has draws the requested font's `.notdef` glyph.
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

    sans := environment_variable("JAI_UI_FONT");
    mono := environment_variable("JAI_UI_MONO_FONT");

    if sans.count array_add(*sans_paths, sans);
    if mono.count array_add(*mono_paths, mono);

    #if OS == .MACOS || OS == .WASM {
        array_add(*sans_paths, "/System/Library/Fonts/Helvetica.ttc");
        array_add(*sans_paths, "/System/Library/Fonts/SFNS.ttf");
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
        array_add(*sans_paths, "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
        array_add(*sans_paths, "/usr/share/fonts/dejavu/DejaVuSans.ttf");
        array_add(*sans_paths, "/usr/share/fonts/TTF/DejaVuSans.ttf");
        array_add(*sans_paths, "/usr/share/fonts/liberation/LiberationSans-Regular.ttf");
        array_add(*mono_paths, "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf");
        array_add(*mono_paths, "/usr/share/fonts/dejavu/DejaVuSansMono.ttf");
        array_add(*mono_paths, "/usr/share/fonts/TTF/DejaVuSansMono.ttf");
        array_add(*mono_paths, "/usr/share/fonts/liberation/LiberationMono-Regular.ttf");
    }

    return sans_paths, mono_paths, fallback_paths;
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

font_id :: (index: int) -> Font_Id {
    return cast(Font_Id) (index + 2);
}

#scope_export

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

    array_free(text.fonts);
    array_free(text.fallbacks);
    deinit(*text.glyphs);
    deinit(*text.sdf_glyphs);
    deinit(*text.metrics);
    deinit(*text.kerning);
    clear_runs(text);
    deinit(*text.runs);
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
    total := 0.0;
    i := 0;
    previous: u32;

    while i < string_to_measure.count {
        code, size := decode_at(string_to_measure, i);
        total += pair_kerning(text, previous, code, style) + glyph_advance(text, code, style);
        previous = code;
        i += size;
    }

    return total;
}

// Pair adjustment in points. MONO, controls, missing glyphs and cross-face fallback pairs return zero.
// Results are cached by pixel size and Unicode pair; scale conversion happens on every lookup.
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
    if pixels > 65535 return 0;

    text.kerning_lookups += 1;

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

    glyph := get_glyph(text, code, style.font, style.size);

    return glyph.advance / text.scale;
}

// Caret position in points at a UTF-8 byte boundary, including the pair adjustment to the next glyph.
// Use the whole line so a caret before V in AV sits where V is drawn, rather than at the unkerned A advance.
//
// ```jai
// text: Text_System;
// defer free(*text);
// assert(text_offset_x(*text, "abc", 2, .{ size = 10 }) == 12);
// ```
text_offset_x :: (text: *Text_System, line: string, offset: int, style: Text_Style) -> float {
    offset = clamp(offset, 0, line.count);
    width := text_width(text, string.{ offset, line.data }, style);

    if offset > 0 && offset < line.count {
        left := decode_at(line, previous_code_point(line, offset));
        right := decode_at(line, offset);
        width += pair_kerning(text, left, right, style);
    }

    return width;
}

// The byte offset in `string_to_measure` of the grapheme boundary nearest to horizontal position `x`.
//
// - text: the text system holding the fonts.
// - string_to_measure: the UTF-8 text.
// - style: the font and size the text is drawn with.
// - x: the position in points from the start of the text. Zero or less gives 0.
//
// ```jai
// text: Text_System;
// defer free(*text);
// index := index_at_x(*text, "abcdef", .{ size = 10 }, 13); // x = 13 falls in the third character
// assert(index == 2);
// ```
index_at_x :: (text: *Text_System, string_to_measure: string, style: Text_Style, x: float) -> int {
    if x <= 0 return 0;

    position := 0.0;
    pen := 0.0;
    i := 0;
    previous: u32;

    while i < string_to_measure.count {
        next, error := next_grapheme(string_to_measure, i);
        // The renderer replaces malformed bytes, so hit testing must still advance over them.
        if error.kind != .NONE next = max(i + 1, next);

        j := i;

        while j < next {
            code, bytes := decode_at(string_to_measure, j);
            pen += pair_kerning(text, previous, code, style) + glyph_advance(text, code, style);
            previous = code;
            j += bytes;
        }

        boundary := pen;
        if next < string_to_measure.count boundary += pair_kerning(text, previous, decode_at(string_to_measure, next), style);
        if x < (position + boundary) / 2 return i;

        position = boundary;
        i = next;
    }

    return string_to_measure.count;
}

#scope_module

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

#scope_export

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
    if font == .SANS || font == .MONO {
        index := ifx font == .MONO && text.mono >= 0 then text.mono else text.sans;

        if index < 0 {
            add_synthetic_font(text);
            index = text.sans;
        }

        return index;
    }

    index := cast(int) font - 2;

    assert(index < text.fonts.count, "Font_Id % names no font: this text system has % fonts", cast(int) font, text.fonts.count);

    return index;
}

pixel_size :: (text: *Text_System, size: float) -> int {
    return max(cast(int) round_to_whole(size * text.scale), 1);
}

// The font that supplies the glyph for `code` and its glyph index there: the requested font, then each
// fallback, then the requested font's `.notdef` glyph (index 0) when none has it. A font without a face
// has no glyphs at all.
find_glyph :: (text: *Text_System, code: u32, primary: int) -> int, FT_UInt {
    font := text.fonts[primary];

    if font.face {
        index := FT_Get_Char_Index(font.face, code);
        if index != 0 return primary, index;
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
// row; when it has no room it is marked `full` and the result is false.
atlas_add :: (atlas: *Atlas, bitmap: FT_Bitmap) -> x: int, y: int, ok: bool {
    width := cast(int) bitmap.width;
    height := cast(int) bitmap.rows;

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
    glyph: Glyph;

    chosen, face_index := find_glyph(text, code, primary);

    font := text.fonts[chosen];

    if !font.face return glyph;

    FT_Set_Pixel_Sizes(font.face, 0, cast(FT_UInt) pixels);

    if FT_Load_Glyph(font.face, face_index, FT_LOAD_DEFAULT) != 0 return glyph;

    slot := font.face.glyph;

    glyph.advance = round_to_whole(cast(float) slot.advance.x / 64.0);

    if FT_Render_Glyph(slot, FT_Render_Mode.NORMAL) != 0 return glyph;

    bitmap := slot.bitmap;
    if bitmap.width == 0 || bitmap.rows == 0 return glyph;

    atlas := *text.atlas;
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

    glyph := rasterize_sdf(text, code, index);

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

rasterize_sdf :: (text: *Text_System, code: u32, primary: int) -> Sdf_Glyph {
    glyph: Sdf_Glyph;

    chosen, face_index := find_glyph(text, code, primary);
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
    glyph: Glyph;
}

// A string laid out once: where each visible glyph goes and how wide the whole is. Measuring a node
// and drawing it both read one, so each glyph and kerning pair is looked up once per string, not
// once per use.
Shaped_Run :: struct {
    text: string; // a copy; the run is looked up by a hash of it
    font: Font_Id;
    size: float;
    width: float; // as `text_width` measures it
    drawn: float; // how far drawing moves the pen
    glyphs: [..] Shaped_Glyph;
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

        copy := cast(*u8) (run + 1);

        memcpy(copy, string_to_shape.data, string_to_shape.count);
        run.text = .{ string_to_shape.count, copy };
    } else {
        run = cast(*Shaped_Run) alloc(size_of(Shaped_Run), temp);
        Initialize(run);
        run.glyphs.allocator = temp;
        run.text = string_to_shape;
    }

    run.font = style.font;
    run.size = style.size;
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
    pen := 0.0;
    total := 0.0;
    previous: u32;
    i := 0;

    font := text.fonts[font_index(text, style.font)];
    real := font && font.face;

    while i < string_to_shape.count {
        code, size := decode_at(string_to_shape, i);

        i += size;

        kern := pair_kerning(text, previous, code, style);

        previous = code;

        pen += kern;
        total += kern;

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

        if glyph.visible array_add(*run.glyphs, .{ x = pen, glyph = glyph });

        pen += advance;
    }

    run.width = total;
    run.drawn = pen;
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
    free(run, text.run_allocator);
}

// Forget every shaped run. Called when something a run depends on changes: the fonts, the scale or
// the glyph atlas.
clear_runs :: (text: *Text_System) {
    for text.runs free_run(text, it);
    table_reset(*text.runs);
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
