// Window, shader, immediate-mode and font records.

// Which way y grows. RIGHT_HANDED puts the origin at the bottom left with y up; LEFT_HANDED puts it
// at the top left with y down.
Simp_Coordinate_System :: enum u8 {
    LEFT_HANDED :: 0;
    RIGHT_HANDED :: 1;
}

// Renderer state for one window, kept in `window_infos`.
Window_Info :: struct {
    window: Window_Type;
    window_width, window_height: s32;
    wanted_msaa: s32;
    msaa: s32;

    // Desktop pixels per drawing unit; above 1 on high-density displays.
    pixel_scale := 1.0;

    backend_initted_for_this_window := false;
    specific: Window_Info_Platform_Specific;
}

Shader :: struct {
    using platform: Shader_Platform;
}

// One corner of an immediate-mode primitive.
Immediate_Vertex :: struct {
    position: Vector3;
    color_scale: Vector4;
    uv0: Vector2;
    uv1: Vector2;
    normal: Vector3;
    tangent: Vector4;
}

// The vertices queued for the next draw call, and the target they will be drawn to.
Immediate_State :: struct {
    current_window_info: Window_Info;

    current_shader: *Shader;
    texture_render_target: *Texture;
    num_vertices: s32;

    MAX_VERTICES :: 2400;
    vertices: [MAX_VERTICES] Immediate_Vertex;

    specific: Backend_Platform_Specific;

    coordinate_system := Simp_Coordinate_System.RIGHT_HANDED;
}

// A read of texture pixels into a bitmap that can finish later; see `pixel_read_begin`.
Pixel_Read :: struct {
    dest_format: Texture_Format;
    dest_srgb: bool;
    dest_width, dest_height: s32;

    flip := false;

    using platform_specific: Pixel_Read_Platform;
}

// Per-call text options.
Font_Effects :: enum_flags u32 {
    SMALLCAPS :: 0x1;
    LINING_FIGURES :: 0x2;
    NO_KERNING :: 0x4;
    LEFT_JUSTIFIED :: 0x8;
}

// Simp's part of `context`.
Simp_Context :: struct {
    // Multiplied into the colour of prepared text.
    text_color := Vector4.{ 1, 1, 1, 1 };
}

#add_context simp: Simp_Context;

// A glyph in a font's atlas.
Glyph_Data :: struct {
    utf32: u32;
    glyph_index_within_font: u32;

    // Position and size in the atlas page.
    x0, y0: s16;
    width, height: u32;

    offset_x, offset_y: s16;

    ascent: s16;
    advance: s16;

    page: *Font_Page;
}

// One atlas texture, with its CPU copy and the rows packed into it.
Font_Page :: struct {
    texture: Texture;
    bitmap_data: *Bitmap;

    line_cursor_y: s16;
    lines: [..] *Font_Line;

    dirty := false;
}

// A row of glyphs in a page.
Font_Line :: struct {
    page: *Font_Page;

    bitmap_cursor_x: s16;
    bitmap_cursor_y: s16;

    height: int;
}

// A textured rectangle for one glyph. `ul` and `lr` are opposite corners and `uv0`, `uv1` the atlas
// coordinates at them; the other fields give the same box as four points and a UV range.
Font_Quad :: struct {
    ul, lr: Vector2;
    uv0, uv1: Vector2;
    color := Vector4.{ 1, 1, 1, 1 };

    p0, p1, p2, p3: Vector2;
    u0, v0, u1, v1: float;

    glyph: *Glyph_Data;
}

// OpenType layout structures used for substitution features.

// A run of glyph ids, from `start` to `end`, and the coverage index of its first glyph.
Font_Range_Record :: struct {
    start, end: s32;
    start_coverage_index: s32;
}

// Which glyphs a lookup applies to: a list of glyph ids (format 1) or ranges (format 2).
Font_Coverage_Table :: struct {
    format: s64;

    glyphs: [] u16;
    range_records: [] Font_Range_Record;
}

Font_Sequence_Table_Entry :: struct {
    glyphs: [] u16;
}

Font_Lookup_Subtable :: struct {
    format: s64;
    coverage_table: *Font_Coverage_Table;

    delta_glyph_id: s64;
    glyphs: [] u16;
    sequence_table: [] Font_Sequence_Table_Entry;
}

Font_Lookup_Table :: struct {
    lookup_type: s32;
    lookup_flags: u32;

    subtables: [] Font_Lookup_Subtable;
}

Font_Feature :: struct {
    feature_tag: u32;
    feature_tables_pointer: *u8;
    expanded: bool;

    lookup_lists: [] u16;
    lookup_tables: [] Font_Lookup_Table;
}

// A font at one size with its glyph cache, features and prepared text.
Dynamic_Font :: struct {
    name: string;
    latin_font: *Dynamic_Font;

    glyph_lookup: Table(int, *Glyph_Data);

    private1: FT_Face;

    character_range_low: int;
    character_range_high: int;

    character_height: int;
    default_line_spacing: int;
    max_ascender: int;
    max_descender: int;
    typical_ascender: int;
    typical_descender: int;
    em_width: int;

    // Device pixels per drawing unit the glyphs were made for.
    pixel_scale := 1.0;

    y_offset_for_my_latin_characters: float;
    y_offset_for_centering: int;

    use_other_font_for_latin_always: bool;
    reversed: bool;
    glyph_conversion_failed: bool;
    glyph_index_for_unknown_character: u32;
    utf32_for_unknown_character := 0xfffd;

    features: [..] Font_Feature;

    feature_smallcaps: *Font_Feature;
    feature_ligatures: *Font_Feature;
    feature_lining_numbers: *Font_Feature;

    temporary_glyphs: [..] *Glyph_Data;
    temporary_glyphs_byte_offsets: [..] int;
    temporary_glyphs_width_in_pixels: s64;

    current_quads: [..] Font_Quad;
}
