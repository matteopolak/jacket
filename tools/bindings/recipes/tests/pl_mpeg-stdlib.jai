// The standard library's `pl_mpeg` is the version the project adds, not the default one.

#import "Basic";
#import "pl_mpeg";

Library :: #import "Extensions/Bindings/Pl_Mpeg";

main :: () {
    #assert type_of(plm_create_with_memory) == type_of(Library.plm_create_with_memory);

    print("ok\n");
}

// Ours: checks our own recipes
