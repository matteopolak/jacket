// The standard library's `MojoShader` is the version the project adds, not the default one.

#import "Basic";
#import "MojoShader";

Library :: #import "Extensions/Bindings/MojoShader";

main :: () {
    #assert MOJOSHADER_VERSION == Library.MOJOSHADER_VERSION;
    #assert type_of(MOJOSHADER_parse) == type_of(Library.MOJOSHADER_parse);

    print("ok\n");
}

// Ours: checks our own recipes
