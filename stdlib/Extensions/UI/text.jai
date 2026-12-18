// Fonts, glyph rasterizing (FreeType), the glyph atlas and text measuring.
//
// Sizes are logical points. Glyphs are rasterized at `size * scale` pixels so text is sharp on a
// high-density display, and measured back in points. A font without a face (`face == null`) has
// synthetic fixed metrics: layout and tests work without any font file or native library.

// Which font a piece of text uses.
//
// ```jai
// style := Text_Style.{ font = .MONO, size = 14 };
// assert(style.font == .MONO);
// ```
Font_Slot :: enum u8 {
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
    font: Font_Slot;
    size: float = 14; // points
    color: Color = .{ 1, 1, 1, 1 };
}

#scope_module

// A loaded font file. Created by `load_font` and owned by the `Text_System`.
Font :: struct {
    face: FT_Face;
    data: [..] u8; // the file, which FreeType reads from for the face's lifetime
    name: string;
}

#scope_export

#scope_module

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

#scope_export

// Vertical metrics in points.
Font_Metrics :: struct {
    ascent: float;
    descent: float;
    line_height: float;
}

#scope_module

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
    fonts: [..] *Font; // 0 is SANS, 1 is MONO, the rest are fallbacks for missing glyphs
    glyphs: Table(u64, Glyph);
    metrics: Table(u64, Font_Metrics);
    kerning: Table(u64, float); // pair adjustments in device pixels
    atlas: Atlas;
    scale: float = 1; // device pixels per point
    runs: Table(u64, *Shaped_Run); // strings already shaped, by font, size and text
    pool: Small_Pool; // where the shaped runs live
    glyph_lookups: int; // `get_glyph` calls since the system was made, for tests and benches
    kerning_lookups: int; // `pair_kerning` calls that reached the cache
}

// Open the font file at `path` into the next slot. Returns false when it cannot be read or parsed.
//
// - text: the text system to add the font to.
// - path: the font file to read.
//
// ```jai,no_run
// ui := headless();
// defer free(*ui);
// if !load_font(*ui.text, "fonts/Inter-Regular.ttf") print("font missing\n");
// ```
load_font :: (text: *Text_System, path: string) -> bool {
    data, ok := read_entire_file(path);
    if !ok return false;

    return load_font_data(text, data, path);
}

// Open a font from bytes (which the text system keeps and frees).
//
// - text: the text system to add the font to.
// - data: the font file's bytes. The call takes ownership: it copies them and frees `data`, even on
//   failure.
// - name: a label for the font, copied.
//
// ```jai,no_run
// ui := headless();
// defer free(*ui);
// #import "File";
//
// data := read_entire_file("fonts/Inter-Regular.ttf");
// load_font_data(*ui.text, data, "Inter");
// ```
load_font_data :: (text: *Text_System, data: string, name: string = "") -> bool {
    if !text.library {
        if FT_Init_FreeType(*text.library) != 0 {
            free(data.data);
            return false;
        }
    }

    font := New(Font);

    array_resize(*font.data, data.count);
    memcpy(font.data.data, data.data, data.count);
    free(data.data);
    font.name = copy_string(name);

    if FT_New_Memory_Face(text.library, font.data.data, cast(FT_Long) font.data.count, 0, *font.face) != 0 {
        array_free(font.data);
        free(font);
        return false;
    }

    array_add(*text.fonts, font);
    clear_runs(text);

    return true;
}

#scope_module

// Add a fixed-metrics font (no glyphs are drawn) to the next slot.
//
// - text: the text system to add the font to.
//
// ```jai
// ui := headless();
// defer free(*ui);
// width := text_width(*ui.text, "abcde", .{ size = 10 });
// assert(width == 30); // every character is 0.6 of the size wide
// ```
add_synthetic_font :: (text: *Text_System) {
    array_add(*text.fonts, New(Font));
    clear_runs(text);
}

#scope_export

// Load the platform's usual fonts: a sans font into slot 0, a monospace font into slot 1, then a
// few fallbacks for symbols and CJK. On success they replace any fonts loaded before. The environment variables `JAI_UI_FONT` and
// `JAI_UI_MONO_FONT` name font files that are tried first for the sans and monospace slots.
//
// Returns "" on success. When no sans or no monospace font can be loaded it returns a message that
// names the slot and says to set `JAI_UI_FONT` or `JAI_UI_MONO_FONT`, and adds no font at all, so
// the caller decides (`add_synthetic_font` gives fixed metrics without glyphs).
//
// - text: the text system to fill.
//
// ```jai,no_run
// ui := headless();
// defer free(*ui);
// error := load_system_fonts(*ui.text);
// assert(error == "", error);
// ```
load_system_fonts :: (text: *Text_System) -> string {
    sans := environment_variable("JAI_UI_FONT");
    mono := environment_variable("JAI_UI_MONO_FONT");

    sans_paths: [..] string;
    mono_paths: [..] string;
    fallback_paths: [..] string;

    defer array_free(sans_paths);
    defer array_free(mono_paths);
    defer array_free(fallback_paths);

    if sans.count array_add(*sans_paths, sans);
    if mono.count array_add(*mono_paths, mono);

    #if OS == .MACOS {
        array_add(*sans_paths, "/System/Library/Fonts/Helvetica.ttc");
        array_add(*sans_paths, "/System/Library/Fonts/SFNS.ttf");
        array_add(*mono_paths, "/System/Library/Fonts/Menlo.ttc");
        array_add(*mono_paths, "/System/Library/Fonts/SFNSMono.ttf");
        array_add(*fallback_paths, "/System/Library/Fonts/Apple Symbols.ttf");
        array_add(*fallback_paths, "/System/Library/Fonts/Supplemental/Arial Unicode.ttf");
    } else #if OS == .WINDOWS {
        array_add(*sans_paths, "C:/Windows/Fonts/segoeui.ttf");
        array_add(*sans_paths, "C:/Windows/Fonts/arial.ttf");
        array_add(*mono_paths, "C:/Windows/Fonts/consola.ttf");
        array_add(*mono_paths, "C:/Windows/Fonts/cour.ttf");
        array_add(*fallback_paths, "C:/Windows/Fonts/seguisym.ttf");
    } else {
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

    return load_fonts_from(text, sans_paths, mono_paths, fallback_paths);
}

#scope_module

// `load_system_fonts` for these candidate files: the first sans file that loads, the first
// monospace file that loads, then every fallback that loads. Nothing is added when either of the
// first two is missing.
//
// - text: the text system to fill.
// - sans_paths: candidates for slot 0, in order.
// - mono_paths: candidates for slot 1, in order.
// - fallback_paths: fonts for glyphs the first two lack; each that loads is added.
load_fonts_from :: (text: *Text_System, sans_paths: [] string, mono_paths: [] string, fallback_paths: [] string) -> string {
    first := text.fonts.count;

    for sans_paths if load_font(text, it) break;

    if text.fonts.count == first {
        return "UI: no sans font found; set JAI_UI_FONT to a .ttf or .ttc file";
    }

    count := text.fonts.count;

    for mono_paths if load_font(text, it) break;

    if text.fonts.count == count {
        release_fonts_from(text, first);

        return "UI: no monospace font found; set JAI_UI_MONO_FONT to a .ttf or .ttc file";
    }

    for fallback_paths load_font(text, it);

    // The new fonts take slots 0 and 1: release the ones the text system had before.
    release_fonts_before(text, first);

    return "";
}

#scope_export

#scope_module

// Frees the fonts in slots before `count`, moving the later ones down to slot 0.
release_fonts_before :: (text: *Text_System, count: int) {
    if count <= 0 return;

    for 0..count - 1 {
        font := text.fonts[it];

        if font.face FT_Done_Face(font.face);

        array_free(font.data);
        free(font.name.data);
        free(font);
    }

    for count..text.fonts.count - 1 text.fonts[it - count] = text.fonts[it];

    text.fonts.count -= count;

    clear_runs(text);
    table_reset(*text.glyphs);
    table_reset(*text.metrics);
    table_reset(*text.kerning);
}

// Frees the fonts in slots `first` and up, leaving the earlier ones.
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

#scope_export

// Release every font and the glyph cache.
//
// - text: the text system to release. It is reset to empty.
//
// ```jai
// ui := headless();
// free(*ui);
// ```
free :: (text: *Text_System) {
    release_fonts_from(text, 0);

    if text.library FT_Done_FreeType(text.library);

    array_free(text.fonts);
    deinit(*text.glyphs);
    deinit(*text.metrics);
    deinit(*text.kerning);
    clear_runs(text);
    deinit(*text.runs);
    pool_release(*text.pool);
    array_free(text.atlas.pixels);
    text.* = .{};
}

// Set the device scale; glyphs rasterized at another scale stay in the cache under their own size.
//
// - text: the text system to change.
// - scale: device pixels per point. Values under 0.25 are raised to 0.25.
//
// ```jai
// ui := headless();
// defer free(*ui);
// set_scale(*ui.text, 2); // a Retina display
// ```
set_scale :: (text: *Text_System, scale: float) {
    text.scale = max(scale, 0.25);
    clear_runs(text);
}

// Ascent, descent and line height of a font slot at `size` points.
//
// - text: the text system holding the fonts.
// - slot: which font to measure.
// - size: the font size in points.
//
// ```jai
// ui := headless();
// defer free(*ui);
// metrics := font_metrics(*ui.text, .SANS, 20);
// assert(metrics.line_height > 0);
// ```
font_metrics :: (text: *Text_System, slot: Font_Slot, size: float) -> Font_Metrics {
    index := font_index(text, slot);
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
// ui := headless();
// defer free(*ui);
// assert(text_width(*ui.text, "ten chars!", .{ size = 10 }) == 60);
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
// ui := headless();
// defer free(*ui);
// assert(pair_kerning(*ui.text, #char "A", #char "V", .{ font = .MONO }) == 0);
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
// ui := headless();
// defer free(*ui);
// assert(glyph_advance(*ui.text, #char "a", .{ size = 10 }) == 6);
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
// ui := headless();
// defer free(*ui);
// assert(text_offset_x(*ui.text, "abc", 2, .{ size = 10 }) == 12);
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
// ui := headless();
// defer free(*ui);
// index := index_at_x(*ui.text, "abcdef", .{ size = 10 }, 13); // x = 13 falls in the third character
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

// The glyph for `code` in a font slot at `size` points, rasterized into the atlas on first use.
// Falls back through the later fonts when the slot's font has no glyph for it.
//
// - text: the text system holding the fonts and atlas.
// - code: the code point.
// - slot: which font to prefer.
// - size: the font size in points.
get_glyph :: (text: *Text_System, code: u32, slot: Font_Slot, size: float) -> Glyph {
    text.glyph_lookups += 1;

    index := font_index(text, slot);
    pixels := pixel_size(text, size);

    key := (cast(u64) index << 40) | (cast(u64) pixels << 24) | code;
    found := table_find_pointer(*text.glyphs, key);

    if found return found.*;

    glyph := rasterize(text, code, index, pixels);

    table_set(*text.glyphs, key, glyph);

    return glyph;
}

// Forget the cached glyphs and clear the atlas, when it ran out of room. Called at the start of a frame.
//
// - text: the text system whose atlas to check.
reset_atlas_if_full :: (text: *Text_System) -> bool {
    if !text.atlas.full return false;

    table_reset(*text.glyphs);
    clear_runs(text);
    array_reset(*text.atlas.pixels);
    text.atlas.pen_x = 0;
    text.atlas.pen_y = 0;
    text.atlas.row_height = 0;
    text.atlas.full = false;
    text.atlas.version += 1;

    return true;
}

#scope_module

font_index :: (text: *Text_System, slot: Font_Slot) -> int {
    index := cast(int) slot;
    if index < text.fonts.count return index;
    if text.fonts.count return text.fonts.count - 1;

    // No fonts loaded yet: give the system a synthetic one so every call works.
    add_synthetic_font(text);

    return 0;
}

pixel_size :: (text: *Text_System, size: float) -> int {
    return max(cast(int) round_half_up(size * text.scale), 1);
}

rasterize :: (text: *Text_System, code: u32, primary: int, pixels: int) -> Glyph {
    glyph: Glyph;

    // Try the slot's font, then each fallback, for a glyph that exists.
    chosen := primary;
    face_index: FT_UInt;

    for i: 0..text.fonts.count - 1 {
        candidate := ifx i == 0 then primary else i - 1;
        font := text.fonts[candidate];

        if !font || !font.face continue;

        face_index = FT_Get_Char_Index(font.face, code);

        if face_index != 0 {
            chosen = candidate;
            break;
        }
    }

    font := text.fonts[chosen];
    if !font || !font.face return glyph;

    FT_Set_Pixel_Sizes(font.face, 0, cast(FT_UInt) pixels);

    if FT_Load_Glyph(font.face, face_index, FT_LOAD_DEFAULT) != 0 return glyph;

    slot := font.face.glyph;

    glyph.advance = round_half_up(cast(float) slot.advance.x / 64.0);

    if FT_Render_Glyph(slot, FT_Render_Mode.NORMAL) != 0 return glyph;

    bitmap := slot.bitmap;
    if bitmap.width == 0 || bitmap.rows == 0 return glyph;

    atlas := *text.atlas;
    width := cast(int) bitmap.width;
    height := cast(int) bitmap.rows;

    if atlas.pen_x + width + 1 > atlas.width {
        atlas.pen_x = 0;
        atlas.pen_y += atlas.row_height + 1;
        atlas.row_height = 0;
    }

    if atlas.pen_y + height + 1 > atlas.height {
        atlas.full = true;
        return glyph;
    }

    if atlas.pixels.count == 0 {
        array_resize(*atlas.pixels, atlas.width * atlas.height);
        memset(atlas.pixels.data, 0, atlas.pixels.count);
    }

    for row: 0..height - 1 {
        source := bitmap.buffer + row * bitmap.pitch;
        destination := atlas.pixels.data + (atlas.pen_y + row) * atlas.width + atlas.pen_x;
        memcpy(destination, source, width);
    }

    glyph.left = cast(float) slot.bitmap_left;
    glyph.top = cast(float) slot.bitmap_top;
    glyph.width = cast(float) width;
    glyph.height = cast(float) height;
    glyph.u0 = cast(float) atlas.pen_x / atlas.width;
    glyph.v0 = cast(float) atlas.pen_y / atlas.height;
    glyph.u1 = cast(float) (atlas.pen_x + width) / atlas.width;
    glyph.v1 = cast(float) (atlas.pen_y + height) / atlas.height;
    glyph.visible = true;

    atlas.pen_x += width + 1;
    atlas.row_height = max(atlas.row_height, height);
    atlas.version += 1;

    return glyph;
}

// Metrics of a font without a face, as fractions of the size.
SYNTHETIC_ASCENT :: 0.8;
SYNTHETIC_DESCENT :: 0.2;
SYNTHETIC_ADVANCE :: 0.6;
SYNTHETIC_LINE_HEIGHT :: 1.25;

#scope_module

// A string laid out once: where each visible glyph goes and how wide the whole is. Measuring a node
// and drawing it both read one, so each glyph and kerning pair is looked up once per string, not
// once per use.
Shaped_Glyph :: struct {
    x: float; // from the start of the string, in points
    glyph: Glyph;
}

Shaped_Run :: struct {
    text: string; // a copy; the run is looked up by a hash of it
    font: Font_Slot;
    size: float;
    width: float; // as `text_width` measures it
    drawn: float; // how far drawing moves the pen
    glyphs: [..] Shaped_Glyph;
}

TEXT_RUNS_MAX :: 32768; // runs kept; the cache starts over when it is full
TEXT_RUN_BYTES_MAX :: 256; // longer strings are shaped for one use and not kept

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
        run = pool_new(*text.pool, Shaped_Run);
        run.glyphs.allocator = pool_allocator(*text.pool);

        copy := cast(*u8) pool_take(*text.pool, string_to_shape.count);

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
        if old free_run(old.*);
        else if text.runs.count >= TEXT_RUNS_MAX {
            clear_runs(text);
        }

        table_set(*text.runs, key, run);
    }

    return run;
} @jailint_allow(float_equality) // a run belongs to exactly the size it was shaped at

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

free_run :: (run: *Shaped_Run) {
    pool_free(run.text.data);
    array_free(run.glyphs);
    pool_free(run);
}

// Forget every shaped run. Called when something a run depends on changes: the fonts, the scale or
// the glyph atlas.
clear_runs :: (text: *Text_System) {
    for text.runs free_run(it);
    table_reset(*text.runs);
}

#scope_export

// Width of `string_to_measure` in points, from the cache of shaped runs: the same number as
// `text_width`, looked up once per string, font and size instead of per glyph.
//
// ```jai
// ui := headless();
// defer free(*ui);
// style := Text_Style.{ size = 10 };
// assert(shaped_width(*ui.text, "abcde", style) == text_width(*ui.text, "abcde", style));
// ```
shaped_width :: (text: *Text_System, string_to_measure: string, style: Text_Style) -> float {
    return shaped_run(text, string_to_measure, style).width;
}
