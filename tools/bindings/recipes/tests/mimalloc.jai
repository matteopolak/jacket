// Run by tools/bindings/recipe_tests.py for each tested version of the `mimalloc` recipe.

#import "Basic";
#import "Extensions/Bindings/Mimalloc";

main :: () {
    // 224 is 2.2.4, and 20506 is 2.5.6.
    version := mi_version();
    digits: s32 = ifx version < 1000 then cast(s32) 10 else 100;

    print("version %.%.%\n", version / (digits * digits), version / digits % digits, version % digits);
    assert(version == MI_MALLOC_VERSION);

    block := cast(*u8) mi_zalloc_aligned(100, 256);

    assert(block != null && (cast(u64) block) % 256 == 0);
    assert(mi_usable_size(block) >= 100 && mi_is_in_heap_region(block));
    for 0..99 assert(block[it] == 0);

    block[99] = 7;
    grown := cast(*u8) mi_realloc(block, 100_000);

    assert(grown != null && grown[99] == 7);
    mi_free(grown);

    heap := mi_heap_new();

    assert(heap != null && mi_heap_malloc(heap, 32) != null);
    mi_heap_destroy(heap);

    print("ok\n");
}
