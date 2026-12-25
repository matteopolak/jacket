// The standard library's `freetype` is the version the project adds, not the default one.

#import "Basic";
#import "freetype";

Library :: #import "Extensions/Bindings/FreeType";

main :: () {
    #assert FREETYPE_MINOR == Library.FREETYPE_MINOR;
    #assert type_of(FT_Load_Glyph) == type_of(Library.FT_Load_Glyph);

    print("ok\n");
}

// Ours: checks our own recipes
