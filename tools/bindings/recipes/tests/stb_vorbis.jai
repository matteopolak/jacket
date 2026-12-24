// Run by tools/bindings/recipe_tests.py for each tested version of the `stb_vorbis` recipe.

#import "Basic";
#import "Extensions/Bindings/Stb_Vorbis";

main :: () {
    assert(size_of(stb_vorbis_alloc) == 2 * size_of(*u8));

    // Bytes that are no Ogg stream are refused, with an error.
    junk := u8.[1, 2, 3, 4, 5, 6, 7, 8];
    error: s32;

    assert(stb_vorbis_open_memory(junk.data, junk.count, *error, null) == null);
    assert(error != 0);

    print("ok\n");
}
