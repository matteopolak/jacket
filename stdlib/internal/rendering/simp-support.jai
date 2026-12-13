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
    dest_width: s32;
    dest_height: s32;
    // Size of the result in bytes.
    dest_size: s64;
    // The render target the read is blitted into, then read from.
    intermediate_texture: Texture;
    using platform: Pixel_Read_Platform;
}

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

    push_context,defer_pop persistent;
    Basic.array_reset_keeping_memory(*font.current_quads);
    pen := x;
    baseline := y;

    conversion_failed := font.glyph_conversion_failed;

    for prepared: font.temporary_glyphs {
        glyph := prepared;

        if apply_effects {
            resolved := font_glyph(font, prepared.utf32, effect_flags);
            if resolved glyph = resolved;
        }

        x0 := cast(float) (pen + glyph.offset_x);
        y1 := cast(float) (baseline + glyph.offset_y);
        x1 := x0 + cast(float) glyph.width;
        y0 := y1 - cast(float) glyph.height;

        if apply_effects && font.y_offset_for_my_latin_characters != 0 && is_latin(prepared.utf32) {
            y0 += font.y_offset_for_my_latin_characters;
            y1 += font.y_offset_for_my_latin_characters;
        }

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

// The windows that have been prepared for drawing.
prepared_windows: [..] Window_Info;
