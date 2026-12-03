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

FT_HAS_VERTICAL :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_VERTICAL);
}

FT_HAS_KERNING :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_KERNING);
}

FT_IS_SCALABLE :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SCALABLE);
}

FT_IS_SFNT :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SFNT);
}

FT_IS_FIXED_WIDTH :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_FIXED_WIDTH);
}

FT_HAS_FIXED_SIZES :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_FIXED_SIZES);
}

FT_HAS_GLYPH_NAMES :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_GLYPH_NAMES);
}

FT_HAS_MULTIPLE_MASTERS :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_MULTIPLE_MASTERS);
}

FT_IS_VARIATION :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_VARIATION);
}

FT_IS_CID_KEYED :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_CID_KEYED);
}

FT_IS_TRICKY :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_TRICKY);
}

FT_HAS_COLOR :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_COLOR);
}

FT_HAS_SVG :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SVG);
}

FT_HAS_SBIX :: (face: FT_Face) -> bool {
    return has_flag(face, FT_FACE_FLAG_SBIX);
}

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
