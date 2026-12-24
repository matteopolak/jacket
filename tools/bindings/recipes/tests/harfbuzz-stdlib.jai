// The standard library's `harfbuzz` is the version the project adds, not the default one.

#import "Basic";
#import "harfbuzz";

Library :: #import "Extensions/Bindings/HarfBuzz/Core";

main :: () {
    #assert HB_VERSION_MINOR == Library.HB_VERSION_MINOR;
    #assert type_of(hb_shape) == type_of(Library.hb_shape);

    print("ok\n");
}

// Ours: checks our own recipes
