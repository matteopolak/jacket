#scope_module
// Per-call state that Simp reads from `context.simp`.
Simp_Context :: struct {
    // The colour that text drawn from a prepared run is multiplied by.
    text_color := Vector4.{ 1, 1, 1, 1 };
}
#scope_export

#add_context simp: Simp_Context;

// Options for laying out and drawing text. `NO_KERNING` and `LEFT_JUSTIFIED` do not change the layout.
// Sources: [@valignatev/hitboxer, main.jai:1722], [@nick-celestin-zizic/joogle, codex_view/src/main.jai:330], [@rezich/entity_storage, examples/game/main.jai:154]
Font_Effects :: enum_flags u32 {
    // Draw digits with the font's lining figures.
    LINING_FIGURES;
    // Draw lower-case letters as small capitals.
    SMALLCAPS;
    NO_KERNING;
    LEFT_JUSTIFIED;
}

// A shader program and where its inputs are.
// Sources: [@hn-2022-05-04-bunnymark-gl-jai-200k-sprites-200fps-31257944], [@yanchith/editor, src/renderer_simp.jai:296], [@dmoa/fishgame, source/main.jai:28]
Shader :: struct {
    using platform: Shader_Platform;
    // Whether it draws with alpha blending.
    alpha_blend: bool;
    // Locations of the vertex attributes and of the texture uniform; -1 when the program has none.
    position_loc: s32 = -1;
    color_scale_loc: s32 = -1;
    normal_loc: s32 = -1;
    tangent_loc: s32 = -1;
    uv_0_loc: s32 = -1;
    uv_1_loc: s32 = -1;
    diffuse_texture_loc: s32 = -1;
}

#scope_module
// The part of a [Shader] that belongs to the graphics API: `gl_handle` for OpenGL.
Shader_Platform :: struct {
    #if render_api == .OPENGL {
        gl_handle: u32;
    }
}
#scope_export

// One corner of a queued triangle.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:35:39], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:10:11], [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:33:09]
Immediate_Vertex :: struct {
    position: Vector3;
    color_scale: Vector4;
    normal: Vector3;
    tangent: Vector4;
    uv0: Vector2;
    uv1: Vector2;
}

// The triangles queued by the `immediate_` procedures and the drawing target they go to.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:10:11], [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:33:09], [@jblow-stream-2021-11-24-make-bananas-run-again-sorry-fake, 0:28:05]
Immediate_State :: struct {
    MAX_VERTICES :: 2400;

    vertices: [MAX_VERTICES] Immediate_Vertex;
    num_vertices: s64;
    current_shader: *Shader;
    current_window_info: Window_Info;
    // The texture being drawn into, or null for the window.
    texture_render_target: *Texture;
    coordinate_system := Simp_Coordinate_System.RIGHT_HANDED;
}

// A glyph drawn into a [Font_Page]: where its coverage is, and how it sits on the baseline. Distances are in device pixels.
// Sources: [@gmoshkin/log_viewer, main.jai:5608]
Glyph_Data :: struct {
    utf32: u32;
    glyph_index_within_font: u32;
    page: *Font_Page;
    // The glyph's top left corner in the page bitmap.
    x0: s16;
    y0: s16;
    width: u32;
    height: u32;
    // Left of the glyph relative to the pen, and its top relative to the baseline.
    offset_x: s16;
    offset_y: s16;
    ascent: s16;
    // How far the pen moves after the glyph.
    advance: s16;
}

// A row of a [Font_Page] that glyphs of similar height are packed into.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:38:16], [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 3:44:37], [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 1:47:01]
Font_Line :: struct {
    page: *Font_Page;
    // Where the next glyph goes in this row.
    bitmap_cursor_x: s16;
    bitmap_cursor_y: s16;
    height: s64;
}

// A bitmap that glyphs are drawn into, and its copy on the graphics card.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:38:16], [@jblow-stream-2022-01-12-dangerous-nights-crew, 3:01:07], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:44]
Font_Page :: struct {
    bitmap_data: *Bitmap;
    texture: Texture;
    lines: [..] *Font_Line;
    // Top of the next new row.
    line_cursor_y: s16;
    // The bitmap changed since the last upload.
    dirty: bool;
}

// One glyph of a prepared run, placed in drawing units with its texture coordinates.
// Sources: [@de-senk/pimp, examples/src/draw_commands.jai:550]
Font_Quad :: struct {
    glyph: *Glyph_Data;
    p0: Vector2;
    p1: Vector2;
    p2: Vector2;
    p3: Vector2;
    u0: float;
    u1: float;
    v0: float;
    v1: float;
    ul: Vector2;
    lr: Vector2;
    uv0: Vector2;
    uv1: Vector2;
    color: Vector4;
}

// Which glyph ids a lookup applies to: a list (format 1) or ranges of ids (format 2).
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:48:58], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:47:22], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:49]
Font_Coverage_Table :: struct {
    format: u16;
    glyphs: [] u16;
    range_records: [] Font_Range_Record;
}

// A range of glyph ids covered by a lookup, and the coverage index of its first id.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:48:58], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:47:22], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:44]
Font_Range_Record :: struct {
    start: u16;
    end: u16;
    start_coverage_index: u16;
}

// The glyphs one input glyph can be replaced by.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:48:58], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:47:22], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:49]
Font_Sequence_Table_Entry :: struct {
    glyphs: [] u16;
}

// One substitution subtable: a constant `delta_glyph_id`, a list of `glyphs`, or a `sequence_table`, by `format`.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:48:58], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:47:22], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:49]
Font_Lookup_Subtable :: struct {
    format: u16;
    coverage_table: *Font_Coverage_Table;
    delta_glyph_id: s32;
    glyphs: [] u16;
    sequence_table: [] Font_Sequence_Table_Entry;
}

// A set of substitution subtables.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:48:58], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:49]
Font_Lookup_Table :: struct {
    lookup_type: s32;
    lookup_flags: u16;
    subtables: [] Font_Lookup_Subtable;
}

// An OpenType substitution feature: `lookup_lists` are indices read straight from the font; `lookup_tables`
// are filled in the first time the feature is used (`expanded`).
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:27:49], [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff, 2:32:32], [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 1:48:27]
Font_Feature :: struct {
    feature_tag: u32;
    // The feature's bytes inside the font's retained table.
    feature_tables_pointer: *u8;
    lookup_lists: [] u16;
    lookup_tables: [] Font_Lookup_Table;
    expanded: bool;
}

// A font at one size: its metrics, its glyphs and the run of text last prepared with it. Make one with `load_font`.
// Sources: [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch, 1:14:18], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 1:15:49], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25]
Dynamic_Font :: struct {
    name: string;
    // The FreeType face, shared by every size of the same file.
    private1: FT_Face;
    // Height in device pixels, and device pixels per drawing unit.
    character_height: int;
    pixel_scale: float = 1;

    default_line_spacing: s64;
    typical_ascender: s64;
    typical_descender: s64;
    max_ascender: s64;
    max_descender: s64;
    em_width: s64;
    // Pixels to add when centring text vertically so that it looks centred.
    y_offset_for_centering: s64;
    character_range_low: int;
    character_range_high: int;

    // What is drawn for characters the font lacks: by default the Unicode replacement character, U+FFFD.
    glyph_index_for_unknown_character: u32;
    utf32_for_unknown_character: u32 = 0xfffd;
    // A font to take Latin characters from, always or only where this one has none.
    latin_font: *Dynamic_Font;
    use_other_font_for_latin_always: bool;

    features: [..] Font_Feature;
    feature_smallcaps: *Font_Feature;
    feature_lining_numbers: *Font_Feature;
    feature_ligatures: *Font_Feature;

    // Rendered glyphs by glyph index.
    glyph_lookup: Table(int, *Glyph_Data);

    // The prepared run: its glyphs, the byte offset of each in the text, and their total advance.
    temporary_glyphs: [..] *Glyph_Data;
    temporary_glyphs_byte_offsets: [..] int;
    temporary_glyphs_width_in_pixels: s64;
    // Some character of the text was not valid or not in the font.
    glyph_conversion_failed: bool;
    current_quads: [..] Font_Quad;
}
