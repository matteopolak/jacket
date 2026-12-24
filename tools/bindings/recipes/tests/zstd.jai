// Run by tools/bindings/recipe_tests.py for each tested version of the `zstd` recipe.

#import "Basic";
#import "Extensions/Bindings/Zstd";

main :: () {
    print("version %\n", to_string(ZSTD_versionString()));

    text := "a line that repeats, a line that repeats, a line that repeats, a line that repeats";
    packed: [256] u8;
    size := ZSTD_compress(packed.data, packed.count, text.data, cast(u64) text.count, 3);

    assert(ZSTD_isError(size) == 0);
    assert(size < cast(u64) text.count);

    unpacked: [256] u8;
    length := ZSTD_decompress(unpacked.data, unpacked.count, packed.data, size);

    assert(ZSTD_isError(length) == 0);
    assert(string.{ cast(s64) length, unpacked.data } == text);

    print("ok\n");
}
