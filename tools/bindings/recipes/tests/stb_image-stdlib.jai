// The standard library's `stb_image` is the version the project adds, not the default one.

#import "Basic";
#import "stb_image";

Library :: #import "Extensions/Bindings/Stb_Image";

main :: () {
    #assert type_of(stbi_load) == type_of(Library.stbi_load);

    print("ok\n");
}

// Ours: checks our own recipes
