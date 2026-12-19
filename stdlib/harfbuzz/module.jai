// Bindings to HarfBuzz, a text shaper: it turns a run of text in one script, language and direction
// into the glyphs of a font and where they go.
//
// Make a face from the font's bytes with `hb_blob_create` and `hb_face_create`, then a font with
// `hb_font_create`. Put the text in a buffer (`hb_buffer_create`, `hb_buffer_add_utf8`), set its
// direction, script and language or guess them with `hb_buffer_guess_segment_properties`, and call
// `hb_shape`. `hb_buffer_get_glyph_infos` and `hb_buffer_get_glyph_positions` give the glyphs.

// WebAssembly has its own declarations, read as the wasm build of the library compiles them
// (tools/native_libs/wasm), with a block for each memory width.
#if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
