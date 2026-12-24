// The standard library's `lz4` is the version the project adds, not the default one.

#import "Basic";
#import "lz4";

Library :: #import "Extensions/Bindings/LZ4";

main :: () {
    #assert type_of(LZ4_versionNumber) == type_of(Library.LZ4_versionNumber);

    print("ok\n");
}

// Ours: checks our own recipes
