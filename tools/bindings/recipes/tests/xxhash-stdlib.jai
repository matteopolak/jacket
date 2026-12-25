// The standard library's `xxHash` is the version the project adds, not the default one.

#import "Basic";
#import "xxHash";

main :: () {
    print("version %.%.%\n", XXH_VERSION_MAJOR, XXH_VERSION_MINOR, XXH_VERSION_RELEASE);
    assert(XXH_versionNumber() == XXH_VERSION_NUMBER);

    data := "abc";

    assert(native_XXH64(data.data, xx data.count, 0) == 0x44bc2cf5ad770999);
    print("ok\n");
}

// Ours: checks our own recipes
