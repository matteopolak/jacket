// Bindings to FreeType, a font rasterizer.
//
// Open the library with `FT_Init_FreeType`, load a font with `FT_New_Face`, choose a size with
// `FT_Set_Pixel_Sizes`, then load and draw glyphs with `FT_Load_Glyph` and `FT_Render_Glyph`.

#if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}

// The face tests of `freetype.h`, which C writes as macros. Each says whether `face` has the property.
FT_HAS_HORIZONTAL :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_HORIZONTAL);
}

// Whether `face` has vertical metrics.
FT_HAS_VERTICAL :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_VERTICAL);
}

// Whether `face` has kerning information.
FT_HAS_KERNING :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_KERNING);
}

// Whether `face` is a scalable outline font.
FT_IS_SCALABLE :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SCALABLE);
}

// Whether `face` uses the SFNT container format, as TrueType and OpenType fonts do.
FT_IS_SFNT :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SFNT);
}

// Whether every glyph of `face` has the same advance width.
FT_IS_FIXED_WIDTH :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_FIXED_WIDTH);
}

// Whether `face` has bitmap strikes at fixed sizes.
FT_HAS_FIXED_SIZES :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_FIXED_SIZES);
}

// Whether `face` has glyph names.
FT_HAS_GLYPH_NAMES :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_GLYPH_NAMES);
}

// Whether `face` is a Multiple Masters font.
FT_HAS_MULTIPLE_MASTERS :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_MULTIPLE_MASTERS);
}

// Whether `face` is a variable font, with variation axes.
FT_IS_VARIATION :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_VARIATION);
}

// Whether `face` is a CID-keyed font.
FT_IS_CID_KEYED :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_CID_KEYED);
}

// Whether `face` is one of the tricky fonts that need their own hinting.
FT_IS_TRICKY :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_TRICKY);
}

// Whether `face` has color glyphs.
FT_HAS_COLOR :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_COLOR);
}

// Whether `face` has SVG glyphs.
FT_HAS_SVG :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SVG);
}

// Whether `face` has sbix bitmap glyphs.
FT_HAS_SBIX :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SBIX);
}

// Whether the sbix bitmaps of `face` are drawn over its outlines.
FT_HAS_SBIX_OVERLAY :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SBIX_OVERLAY);
}

// Whether `face` is a named instance of a variable font: its index has an instance number in bits 16 to 30.
FT_IS_NAMED_INSTANCE :: (face: FT_Face) -> bool {
    return (face.face_index & 0x7fff_0000) != 0;
}

#scope_file

has_flag :: inline (face: FT_Face, flag: type_of(FT_FACE_FLAG_SCALABLE)) -> bool {
    return (face.face_flags & flag) != 0;
}
