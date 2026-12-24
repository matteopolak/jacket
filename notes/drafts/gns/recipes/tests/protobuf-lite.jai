// Run by tools/bindings/recipe_tests.py for each tested version of the `protobuf-lite` recipe.

#import "Basic";
#import "Extensions/Bindings/Protobuf_Lite";

main :: () {
    version := protobuf_lite_version();

    // 3021012 is release 21.12 of the compiler and the C++ library.
    print("version %.%\n", (version / 1000) % 1000, version % 1000);
    print("ok\n");
}
