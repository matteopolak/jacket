#scope_module

// Properties of a [Bitmap].
Bitmap_Traits :: enum_flags u32 {
    // The bitmap owns `data`; `deinit` frees it.
    FREE_DATA_ON_DEINIT;
    // The color channels are sRGB-encoded.
    IS_SRGB;
}

// A pending copy of a render target's pixels to the CPU, started by `pixel_read_begin`.
Pending_Readback :: struct {
    dest_format: Texture_Format;
    dest_srgb: bool;
    dest_width: s32;
    dest_height: s32;
    // Size of the result in bytes.
    dest_size: s64;
    // Reverse the row order.
    flip: bool;
    // The render target the read is blitted into, then read from.
    intermediate_texture: Texture;
    using platform: Pixel_Read_Platform;
}

// How far apart two pixel scales may be and still count as the same.
FONT_SCALE_EPSILON :: 0.001;

// The part of a [Shader] that belongs to the graphics API: `gl_handle` for OpenGL.
Shader_Backend :: struct {
    #if render_api == .OPENGL {
        gl_handle: u32;
    }
}

// Per-call state that Simp reads from `context.simp`.
Simp_Settings :: struct {
    // The colour that text drawn from a prepared run is multiplied by.
    text_color := Vector4.{ 1, 1, 1, 1 };
}

// Returns `pixel_height` times `pixel_scale` rounded to the nearest device pixel, at least 1.
scaled_font_height :: (pixel_height: int, pixel_scale: float) -> int {
    height := cast(int) (pixel_height * pixel_scale + 0.5);
    if height < 1 height = 1;
    return height;
}

// The path of a font file: `basename` in the folder `path`, or `basename` alone for an empty `path`. The caller frees it.
font_path_in :: (path: string, basename: string) -> string {
    if path.count == 0 return Basic.copy_string(basename);
    return Basic.sprint("%/%", path, basename);
}

// The size of a 4 by 4 block of a compressed format in bytes. Asserts for formats that aren't block compressed.
block_byte_size :: (tf: Texture_Format) -> int {
    if tf == .BC1 || tf == .BC4 || tf == .ETC_RGB || tf == .ETC_R || tf == .ETC_RGB_A1 return 8;
    if tf == .BC3 || tf == .BC5 || tf == .BC6 || tf == .BC7 || tf == .ETC_RGBA || tf == .ETC_RG return 16;
    assert(false, "texture format has no block representation");
    return 0;
}

// Returns whether the first `length` bytes at `source` are one complete, valid UTF-8 character.
//
// A null `source` or a `length` outside 1 to 4 gives false.
is_whole_utf8_unit :: (source: *u8, length: s64) -> bool {
    if !source || length < 1 || length > 4 return false;
    _, consumed, result := Unicode.character_utf8_to_utf32(source, length, true);
    return result == .CONVERSION_OK && consumed == length;
}

// `apply_effects` false lays out the glyphs as `prepare_text` and `append_prepare_text` made them.
place_prepared_glyphs :: (font: *Dynamic_Font, x: s64, y: s64, effect_flags: Font_Effects, apply_effects: bool) {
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

// Returns whether two pixel scales differ by less than `FONT_SCALE_EPSILON`.
scales_match :: (a: float, b: float) -> bool {
    return a - b < FONT_SCALE_EPSILON && b - a < FONT_SCALE_EPSILON;
}

// The windows that have been prepared for drawing.
prepared_windows: [..] Window_Info;
