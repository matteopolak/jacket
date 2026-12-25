// Bindings to FreeType, a font rasterizer.
//
// Open the library with `FT_Init_FreeType`, load a font with `FT_New_Face`, choose a size with
// `FT_Set_Pixel_Sizes`, then load and draw glyphs with `FT_Load_Glyph` and `FT_Render_Glyph`.

// The declarations are the recipe's; `jacket dep add freetype@<version>` changes their version.
using Declarations :: #import "Extensions/Bindings/FreeType";
