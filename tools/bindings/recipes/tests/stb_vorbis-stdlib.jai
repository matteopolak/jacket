// The standard library's `stb_vorbis` is the version the project adds, not the default one.

#import "Basic";
#import "stb_vorbis";

Library :: #import "Extensions/Bindings/Stb_Vorbis";

main :: () {
    #assert type_of(stb_vorbis_open_memory) == type_of(Library.stb_vorbis_open_memory);

    print("ok\n");
}

// Ours: checks our own recipes
