// Returns a glyph id as the integer key of the glyph tables.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:37:07], [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 1:55:05]
glyph_id_to_hash_key :: (x: u32) -> int {
    return cast(int) x;
}

// Returns whether `utf32` is an ASCII digit, `0` to `9`.
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:58:21], [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:34:40], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:54:45]
isdigit :: (utf32: u32) -> bool {
    return utf32 >= #char "0" && utf32 <= #char "9";
}

// Returns whether `utf32` is in the Latin ranges: up to U+024F, or U+2000 to U+218F.
// Sources: [@tracemyers/vai, src/render_text.jai:787]
is_latin :: (utf32: u32) -> bool {
    return utf32 <= 0x24f || (utf32 >= 0x2000 && utf32 <= 0x218f);
}

// Returns whether the first `length` bytes at `source` are one complete, valid UTF-8 character.
//
// A null `source` or a `length` outside 1 to 4 gives false.
isLegalUTF8 :: (source: *u8, length: s64) -> bool {
    if !source || length < 1 || length > 4 return false;
    _, consumed, result := Unicode.character_utf8_to_utf32(source, length, true);
    return result == .CONVERSION_OK && consumed == length;
}

// Loads a font file at a size, reusing the font if that file was loaded at that size before. Returns null if the file can't be read.
//
// Files are told apart by their `path` and `name` together, so two fonts with the same `name` in different folders are two fonts.
//
// Sizes are in drawing units. With `pixel_scale` above 1 (a Retina window) the glyphs are made at `pixel_height * pixel_scale`
// device pixels and drawn at 1/`pixel_scale`, so text stays sharp.
// Sources: [@jblow-stream-2022-03-13-ui-situation-uzs406dpshe, 5:13:50], [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 0:25:04], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:26:45]
get_font_at_size :: (path: string, name: string, pixel_height: int, pixel_scale := 1.0) -> *Dynamic_Font {
    device_height := device_font_height(pixel_height, pixel_scale);
    filename := font_file_name(path, name);

    defer Basic.free(filename);
    for entry: dynamic_fonts if entry.key == filename && entry.font.character_height == device_height && same_scale(entry.font.pixel_scale, pixel_scale) return entry.font;

    return load_font(path, name, pixel_height, pixel_scale);
}

#scope_module
// The path of a font file: `basename` in the folder `path`, or `basename` alone for an empty `path`. The caller frees it.
font_file_name :: (path: string, basename: string) -> string {
    if path.count == 0 return Basic.copy_string(basename);
    return Basic.sprint("%/%", path, basename);
}
#scope_export

#scope_module
// How far apart two pixel scales may be and still count as the same.
SCALE_TOLERANCE :: 0.001;
#scope_export

#scope_module
// Returns whether two pixel scales differ by less than `SCALE_TOLERANCE`.
same_scale :: (a: float, b: float) -> bool {
    return a - b < SCALE_TOLERANCE && b - a < SCALE_TOLERANCE;
}
#scope_export

#scope_module
// Returns `pixel_height` times `pixel_scale` rounded to the nearest device pixel, at least 1.
device_font_height :: (pixel_height: int, pixel_scale: float) -> int {
    height := cast(int) (pixel_height * pixel_scale + 0.5);
    if height < 1 height = 1;
    return height;
}
#scope_export

// Loads a font file at one size. Returns `null` when the file cannot be read.
//
// - path: the folder the font file is in. Empty means `basename` is the whole path.
// - basename: the font file, for instance a `.ttf`.
// - pixel_height: how tall the text is in pixels.
// - pixel_scale: device pixels per pixel, for sharp text on a high-density display. Glyphs are made at
//   `pixel_height * pixel_scale` and measured back in `pixel_height` units.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("fonts", "Roboto-Regular.ttf", 24);
// if !font return;
// ```
// Sources: [@qiekn/ootss-cmd, src/ui/fonts.jai:33], [@yasinkaraaslan/6502-jai, examples/01_loading_a_binary/main.jai:46], [@kevinw/jaitro, src/main.jai:369]
load_font :: (path: string, basename: string, pixel_height: int, pixel_scale := 1.0) -> font: *Dynamic_Font {
    persistent := font_context();

    push_context, defer_pop persistent;
    filename := font_file_name(path, basename);

    defer Basic.free(filename);
    loaded := make_loaded_font(filename);
    if !loaded return null;

    result := Basic.New(Dynamic_Font);

    if !initialize_dynamic_font(result, loaded.*, device_font_height(pixel_height, pixel_scale)) {
        Basic.free(result.name);
        Basic.free(result);
        return null;
    }

    result.pixel_scale = pixel_scale;
    Basic.array_add(*dynamic_fonts, Dynamic_Storage.{ result, loaded, Basic.copy_string(filename) });

    return result;
}

// Loads a font from the bytes of a font file at a size. Returns null if they aren't a usable font.
// Sources: [@jblow-stream-2022-03-13-ui-situation-uzs406dpshe, 5:13:50], [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 0:25:04], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:26:45]
get_font_at_size :: (memory: [] u8, pixel_height: int, pixel_scale := 1.0) -> *Dynamic_Font {
    device_height := device_font_height(pixel_height, pixel_scale);

    for entry: dynamic_fonts {
        if entry.loaded.data.data == memory.data && entry.loaded.data.count == memory.count && entry.font.character_height == device_height && same_scale(entry.font.pixel_scale, pixel_scale) return entry.font;
    }

    persistent := font_context();

    push_context, defer_pop persistent;
    loaded: *Loaded_Font;

    for entry: loaded_fonts if entry.font.data.data == memory.data && entry.font.data.count == memory.count {
        loaded = entry.font;
        break;
    }

    if !loaded loaded = make_loaded_font("", memory);
    if !loaded return null;

    result := Basic.New(Dynamic_Font);

    if !initialize_dynamic_font(result, loaded.*, device_font_height(pixel_height, pixel_scale)) {
        Basic.free(result.name);
        Basic.free(result);
        return null;
    }

    result.pixel_scale = pixel_scale;
    Basic.array_add(*dynamic_fonts, Dynamic_Storage.{ result, loaded, "" });

    return result;
}

// Initializes `result` as `loaded_font` at `pixel_height` device pixels.
// Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:23:08], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:37:20], [@jblow-stream-2022-03-14-ui-situation, 1:31:01]
load_font_part_2 :: (result: *Dynamic_Font, loaded_font: Loaded_Font, pixel_height: int) {
    if !initialize_dynamic_font(result, loaded_font, pixel_height) return;
}

// Lets go of a font. Fonts and their glyph atlases are kept for reuse, so this is cheap.
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 2:55:01], [@dlandahl/theos-2, tools/tracer/tracer.jai:926], [@tsoding/jaibreak, src/simp_platform.jai:155]
release_font :: (font: *Dynamic_Font) {
    // Reviewed API retains dynamic fonts/faces/atlas pools in module registries.
}

// Picks the character drawn for code points the font lacks. Returns false if the font doesn't have `utf32`.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:50:04], [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:58:22], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:43:12]
set_unknown_character :: (using font: *Dynamic_Font, utf32: u32) -> bool {
    index := FT_Get_Char_Index(private1, utf32);
    if index == 0 return false;

    glyph_index_for_unknown_character = index;
    utf32_for_unknown_character = utf32;

    return true;
}

// The distance from the top of a line to its baseline, in pixels.
// Sources: [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:02:50], [@tracemyers/vai, src/editor_view.jai:635]
get_baseline_height :: (font: *Dynamic_Font) -> s64 {
    return cast(s64) (cast(float) font.typical_ascender / font.pixel_scale + 0.5);
}

// How far the pen moves after `glyph`, in pixels.
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:58:22], [@jblow-stream-2021-11-24-make-bananas-run-again-sorry-fake, 0:08:10], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:43:06]
get_glyph_width_in_pixels :: (glyph: *Glyph_Data) -> s64 {
    return glyph.advance;
}

// The width in pixels of the one UTF-8 character at `utf8`. A byte sequence that is not valid counts as the font's unknown character.
//
// - utf8: the first byte of the character. A zero byte or null gives 0.
// - effect_flags: `Font_Effects` flags.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("", "Roboto-Regular.ttf", 24);
// width := get_character_width_in_pixels(font, "W".data, 0);
// ```
// Sources: [@jakubmatyszczak/itor, src/main.jai:99]
get_character_width_in_pixels :: (using font: *Dynamic_Font, utf8: *u8, effect_flags: Font_Effects) -> u32 {
    if !utf8 || utf8[0] == 0 return 0;

    count: s64 = 1;
    if utf8[0] >= 0xc2 && utf8[0] <= 0xdf count = 2;
    else if utf8[0] >= 0xe0 && utf8[0] <= 0xef count = 3;
    else if utf8[0] >= 0xf0 && utf8[0] <= 0xf4 count = 4;

    for index: 1..count - 1 if utf8[index] == 0 {
        count = index;
        break;
    }

    code, _, status := Unicode.character_utf8_to_utf32(utf8, count, true);
    if status != .CONVERSION_OK code = cast(u32) utf32_for_unknown_character;

    glyph := font_glyph(font, code, effect_flags);
    if !glyph return 0;

    return cast(u32) (cast(float) glyph.advance / font.pixel_scale + 0.5);
}

// Lays `text` out and returns its width in pixels. `draw_prepared_text` then draws it.
//
// - font: the font to lay the text out in.
// - text: UTF-8.
// - effect_flags: `Font_Effects` flags.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("", "Roboto-Regular.ttf", 24);
// width := prepare_text(font, "Game over");
// draw_prepared_text(font, (800 - width) / 2, 300); // centred
// ```
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:50:44], [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:59:16], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 1:09:07]
prepare_text :: (font: *Dynamic_Font, text: string, effect_flags: Font_Effects = 0) -> (width: s64) {
    convert_to_temporary_glyphs(font, text, effect_flags);
    return cast(s64) (cast(float) font.temporary_glyphs_width_in_pixels / font.pixel_scale + 0.5);
}

// Replaces the font's prepared run with the glyphs of `s`.
// Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:23:08], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:37:20], [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 1:25:27]
convert_to_temporary_glyphs :: (using font: *Dynamic_Font, s: string, effect_flags: Font_Effects) {
    begin_prepare_text(font);
    append_prepare_text(font, s, effect_flags);
}

// Starts a run of text for `append_prepare_text`. Use it, with `end_prepare_text`, to join pieces that
// `prepare_text` can't take in one string.
// Sources: [@tsoding/voronoi-browser, voronoi.jai:330]
begin_prepare_text :: (using font: *Dynamic_Font) {
    persistent := font_context();

    push_context, defer_pop persistent;
    Basic.array_reset_keeping_memory(*temporary_glyphs);
    Basic.array_reset_keeping_memory(*temporary_glyphs_byte_offsets);
    temporary_glyphs_width_in_pixels = 0;
    glyph_conversion_failed = false;
    Basic.array_reset_keeping_memory(*current_quads);
}

// Adds the glyphs of `s` to the run; byte offsets count from the start of this piece.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("", "Roboto-Regular.ttf", 24);
// begin_prepare_text(font);
// append_prepare_text(font, "Hello, ");
// append_prepare_text(font, "world");
// end_prepare_text(font);
// ```
// Sources: [@tsoding/voronoi-browser, voronoi.jai:334]
append_prepare_text :: (using font: *Dynamic_Font, s: string, effect_flags: Font_Effects = 0) {
    persistent := font_context();

    push_context, defer_pop persistent;
    offset: int;
    while offset < s.count {
        code, count, status := Unicode.character_utf8_to_utf32(s.data + offset, s.count - offset, true);
        if status != .CONVERSION_OK {
            glyph_conversion_failed = true;
            code = cast(u32) utf32_for_unknown_character;
            count = 1;
        }

        glyph := font_glyph(font, code, effect_flags);
        if !glyph {
            Basic.array_reset_keeping_memory(*temporary_glyphs);
            Basic.array_reset_keeping_memory(*temporary_glyphs_byte_offsets);
            temporary_glyphs_width_in_pixels = 0;
            glyph_conversion_failed = true;

            return;
        }

        Basic.array_add(*temporary_glyphs, glyph);
        Basic.array_add(*temporary_glyphs_byte_offsets, offset);
        temporary_glyphs_width_in_pixels += glyph.advance;
        offset += count;
    }
}

// Closes the run and lays its glyphs out as `font.current_quads`, with the pen at the origin and the
// baseline at `y = 0`. `draw_prepared_text` draws the same run wherever you like.
// Sources: [@tsoding/voronoi-browser, voronoi.jai:337]
end_prepare_text :: (font: *Dynamic_Font) {
    lay_out_prepared_glyphs(font, 0, 0, 0, false);
}

// Copies the glyph table entries of `source` into `dest`, replacing those with the same key.
// Sources: [@jblow-stream-2022-03-14-ui-situation, 0:34:50], [@jblow-stream-2022-01-12-dangerous-nights-crew, 3:01:08], [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:47:01]
accumulate_glyphs_from_font :: (source: *Dynamic_Font, dest: *Dynamic_Font) {
    persistent := font_context();
    push_context, defer_pop persistent;
    for glyph, key: source.glyph_lookup table_set(*dest.glyph_lookup, key, glyph);
}

// Fills `font.current_quads` with one quad per prepared glyph, laid out from the pen at `x` with the
// baseline at `y`, both in drawing units.
//
// Quad corners are in drawing units; texture coordinates address the glyph's atlas page.
//
// - effect_flags: `Font_Effects` flags. Each glyph is drawn as the font makes its character with these effects, so a run
//   prepared plain is drawn in small capitals or lining figures with `.SMALLCAPS` or `.LINING_FIGURES`, and the reverse.
//   The pen moves by the advances of the glyphs drawn. `.NO_KERNING` and `.LEFT_JUSTIFIED` change nothing.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("", "Roboto-Regular.ttf", 24);
// prepare_text(font, "Total 1234");
// generate_quads_for_prepared_text(font, 20, 40, .SMALLCAPS | .LINING_FIGURES);
// ```
// Sources: [@hfr4/jai_onefile_applications, Draw.jai:410], [@de-senk/pimp, examples/src/draw_commands.jai:540], [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:1170]
generate_quads_for_prepared_text :: (font: *Dynamic_Font, x: s64, y: s64, effect_flags: Font_Effects) {
    lay_out_prepared_glyphs(font, x, y, effect_flags, true);
}

#scope_module
// `apply_effects` false lays out the glyphs as `prepare_text` and `append_prepare_text` made them.
lay_out_prepared_glyphs :: (font: *Dynamic_Font, x: s64, y: s64, effect_flags: Font_Effects, apply_effects: bool) {
    persistent := font_context();

    push_context, defer_pop persistent;
    Basic.array_reset_keeping_memory(*font.current_quads);
    scale := font.pixel_scale;
    inverse := 1.0 / scale;
    pen := cast(s64) (x * scale + 0.5);
    baseline := cast(s64) (y * scale + (ifx y < 0 then -0.5 else 0.5));

    conversion_failed := font.glyph_conversion_failed;

    for prepared: font.temporary_glyphs {
        glyph := prepared;

        if apply_effects {
            resolved := font_glyph(font, prepared.utf32, effect_flags);
            if resolved glyph = resolved;
        }

        x0 := cast(float) (pen + glyph.offset_x) * inverse;
        y1 := cast(float) (baseline + glyph.offset_y) * inverse;
        x1 := x0 + cast(float) glyph.width * inverse;
        y0 := y1 - cast(float) glyph.height * inverse;
        quad: Font_Quad;
        quad.glyph = glyph;
        quad.p0 = .{ x0, y0 };
        quad.p1 = .{ x1, y0 };
        quad.p2 = .{ x1, y1 };
        quad.p3 = .{ x0, y1 };
        quad.u0 = cast(float) glyph.x0 / cast(float) glyph.page.bitmap_data.width;
        quad.u1 = cast(float) (cast(int) glyph.x0 + glyph.width) / cast(float) glyph.page.bitmap_data.width;
        quad.v0 = cast(float) glyph.y0 / cast(float) glyph.page.bitmap_data.height;
        quad.v1 = cast(float) (cast(int) glyph.y0 + glyph.height) / cast(float) glyph.page.bitmap_data.height;
        quad.ul = quad.p0;
        quad.lr = quad.p2;
        quad.uv0 = .{ quad.u0, quad.v1 };
        quad.uv1 = .{ quad.u1, quad.v0 };
        quad.color = context.simp.text_color;
        Basic.array_add(*font.current_quads, quad);
        pen += glyph.advance;
    }

    font.glyph_conversion_failed = conversion_failed;
}
#scope_export

#scope_module
Dynamic_Storage :: struct {
    font: *Dynamic_Font;
    loaded: *Loaded_Font;
    key: string;
}

dynamic_fonts: [..] Dynamic_Storage;
font_pages: [..] *Font_Page;

font_context :: () -> #Context {
    persistent := context;
    persistent.allocator = context.default_allocator;
    assert(persistent.allocator.proc != null, "font pools require a long-lived default allocator");

    // The returned copy outlives this call, so its stack trace must start at the caller's node.
    if persistent.stack_trace persistent.stack_trace = persistent.stack_trace.next;

    return persistent;
}

initialize_dynamic_font :: (result: *Dynamic_Font, loaded_font: Loaded_Font, pixel_height: int) -> bool {
    assert(result != null && loaded_font.face != null && pixel_height > 0 && pixel_height <= 32767);
    persistent := font_context();

    push_context, defer_pop persistent;
    status := FT_Set_Pixel_Sizes(loaded_font.face, 0, cast(u32) pixel_height);
    if status != 0 {
        report_font_error("FreeType font size selection failed", status);
        return false;
    }

    result.private1 = loaded_font.face;
    result.name = Basic.copy_string(loaded_font.name);
    result.character_height = pixel_height;
    face := result.private1;
    metrics := face.size.metrics;

    result.default_line_spacing = (metrics.height + 63) / 64;
    result.typical_ascender = metrics.ascender / 64;
    result.typical_descender = -metrics.descender / 64;
    result.max_ascender = (FT_MulFix(face.bbox.yMax, metrics.y_scale) + 63) / 64;
    result.max_descender = (-FT_MulFix(face.bbox.yMin, metrics.y_scale) + 63) / 64;
    result.em_width = metrics.x_ppem;
    glyph: u32;
    code := FT_Get_First_Char(face, *glyph);

    result.character_range_low = cast(int) code;

    while glyph != 0 {
        result.character_range_high = cast(int) code;
        code = FT_Get_Next_Char(face, code, *glyph);
    }

    if !set_unknown_character(result, 0xfffd) && !set_unknown_character(result, 0x2022) && !set_unknown_character(result, #char "?") {
        context.logger("font has no replacement glyph\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
    }

    return discover_font_features(result);
}

report_font_error :: (message: string, status: FT_Error) {
    context.logger(Basic.tprint("% (FreeType error %)\n", message, status), context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}

font_glyph :: (font: *Dynamic_Font, utf32: u32, effects: Font_Effects) -> *Glyph_Data {
    index := FT_Get_Char_Index(font.private1, utf32);
    if font.latin_font && is_latin(utf32) && (font.use_other_font_for_latin_always || index == 0) return font_glyph(font.latin_font, utf32, effects);

    if index == 0 {
        font.glyph_conversion_failed = true;
        index = font.glyph_index_for_unknown_character;
    }

    if (effects & .LINING_FIGURES) != 0 && isdigit(utf32) index = apply_font_feature(font.feature_lining_numbers, index);
    if (effects & .SMALLCAPS) != 0 && !((effects & .LINING_FIGURES) != 0 && isdigit(utf32)) index = apply_font_feature(font.feature_smallcaps, index);

    key := glyph_id_to_hash_key(index);
    found, cached := table_find(*font.glyph_lookup, key);

    if found return cached;

    persistent := font_context();

    push_context, defer_pop persistent;
    status := FT_Set_Pixel_Sizes(font.private1, 0, cast(u32) font.character_height);
    if status != 0 {
        report_font_error("FreeType glyph pixel size failed", status);
        return null;
    }

    for page: font_pages {
        glyph, error, native_error := atlas_rasterize(page, font.private1, index, utf32);
        if error == .PAGE_FULL continue;

        if error != .NONE || native_error != 0 {
            report_font_error("glyph rasterization failed", native_error);
            return null;
        }

        table_set(*font.glyph_lookup, key, glyph);

        return glyph;
    }

    page := atlas_create_page(font_page_width, font_page_height);
    glyph, error, native_error := atlas_rasterize(page, font.private1, index, utf32);

    if error != .NONE || native_error != 0 {
        atlas_destroy_page(page);
        report_font_error("glyph does not fit configured atlas page or native rasterization failed", native_error);
        return null;
    }

    Basic.array_add(*font_pages, page);
    table_set(*font.glyph_lookup, key, glyph);

    return glyph;
}
