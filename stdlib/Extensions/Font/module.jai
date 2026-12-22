// Fonts and text: loading font files, rasterizing glyphs (FreeType) into an atlas, measuring and laying out
// strings, signed distance glyphs that scale, and what a font file says about itself, including whether its
// license lets a program ship it.
//
// A `Text_System` owns the fonts, the glyph caches and the atlases; a renderer uploads an atlas when its
// `version` changes. Sizes are points, and `set_scale` sets how many device pixels a point is. A text system
// with no font file loaded gets synthetic fixed metrics, so layout and tests work with no font at all.
//
// ```jai
// #import "Extensions/Font";
//
// text: Text_System;
// defer free(*text);
// add_synthetic_font(*text);
// assert(text_width(*text, "abcde", .{ size = 10 }) == 30); // every character is 0.6 of the size wide
// ```
//
// Text in a font file is shaped with HarfBuzz, in the order the bidirectional algorithm shows it, so
// ligatures, marks and right-to-left scripts come out right; see `shaped_run`, and
// `shaped_sdf_run` for SDF glyphs.

#import "Basic";
#import "Extensions/Linear";
#import "Hash_Table";
#import "File";
Files :: #import "Extensions/File";
#import "freetype";
#import "harfbuzz";
using,only(decode_at, previous_code_point) #import "Extensions/Text_Buffer";
using,only(next_grapheme) #import "Extensions/Unicode";
Unicode_Text :: #import "Extensions/Unicode";
#import "Extensions/Color";

#load "text.jai";
#load "sdf_text.jai";
#load "fonts.jai";
#load "sfnt.jai";

#scope_module

Env :: #import "internal/environment";
