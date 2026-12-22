// Run by tools/bindings/recipe_tests.py for each tested version of the `lz4` recipe.

#import "Basic";
#import "Extensions/Bindings/LZ4";

main :: () {
    print("version %\n", to_string(LZ4_versionString()));

    text := "a text that repeats, a text that repeats, a text that repeats, a text that repeats";
    packed: [256] u8;
    unpacked: [256] u8;

    assert(LZ4_compressBound(cast(s32) text.count) <= packed.count);
    size := LZ4_compress_default(text.data, packed.data, cast(s32) text.count, packed.count);

    assert(size > 0 && size < text.count);

    length := LZ4_decompress_safe(packed.data, unpacked.data, size, unpacked.count);

    assert(length == text.count);
    assert(to_string(unpacked.data, length) == text);

    print("ok\n");
}
