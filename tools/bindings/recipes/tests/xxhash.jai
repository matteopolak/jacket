// Run by tools/bindings/recipe_tests.py for each tested version of the `xxhash` recipe.

#import "Basic";
#import "Extensions/Bindings/XxHash";

main :: () {
    number := XXH_versionNumber();

    print("version %.%.%\n", number / 10000, number / 100 % 100, number % 100);

    text := "a text to hash";
    whole := XXH64(text.data, xx text.count, 7);

    // The hash of no bytes, which the format defines.
    assert(XXH64(null, 0, 0) == 0xef46db3751d8e999);

    // The state record is the caller's, so its size must be the library's.
    state: XXH64_state_t;

    assert(XXH64_reset(*state, 7) == .OK);
    assert(XXH64_update(*state, text.data, 5) == .OK);
    assert(XXH64_update(*state, text.data + 5, xx (text.count - 5)) == .OK);
    assert(XXH64_digest(*state) == whole);

    print("ok\n");
}
