// The standard library's `meshoptimizer` is the version the project adds, not the default one.

#import "Basic";
#import "meshoptimizer";

Library :: #import "Extensions/Bindings/MeshOptimizer";

main :: () {
    #assert MESHOPTIMIZER_VERSION == Library.MESHOPTIMIZER_VERSION;
    #assert type_of(meshopt_simplify) == type_of(Library.meshopt_simplify);

    print("ok\n");
}

// Ours: checks our own recipes
