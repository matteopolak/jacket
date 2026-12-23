// Bindings to HarfBuzz, a text shaper: it turns a run of text in one script, language and direction
// into the glyphs of a font and where they go.
//
// Make a face from the font's bytes with `hb_blob_create` and `hb_face_create`, then a font with
// `hb_font_create`. Put the text in a buffer (`hb_buffer_create`, `hb_buffer_add_utf8`), set its
// direction, script and language or guess them with `hb_buffer_guess_segment_properties`, and call
// `hb_shape`. `hb_buffer_get_glyph_infos` and `hb_buffer_get_glyph_positions` give the glyphs.

// The declarations are the recipe's, without `hb-ft.h`; `jacket dep add harfbuzz@<version>` changes their version.
using Declarations :: #import "Extensions/Bindings/HarfBuzz/Core";
