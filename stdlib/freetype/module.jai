// Bindings to FreeType, a font rasterizer.
//
// Open the library with `FT_Init_FreeType`, load a font with `FT_New_Face`, choose a size with
// `FT_Set_Pixel_Sizes`, then load and draw glyphs with `FT_Load_Glyph` and `FT_Render_Glyph`.

#if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}

// The tests of `freetype.h` that C writes as macros. Each says whether `face` has the property.

// Whether `face` has kerning information.
FT_HAS_KERNING :: (face: FT_Face) -> bool {
    return (face.face_flags & FT_FACE_FLAG_KERNING) != 0;
}

// Whether `face` has color glyphs.
FT_HAS_COLOR :: (face: FT_Face) -> bool {
    return (face.face_flags & FT_FACE_FLAG_COLOR) != 0;
}
