// Run by tools/bindings/recipe_tests.py for each tested version of the `rpmalloc2` recipe.

#import "Basic";
#import "Extensions/Bindings/Rpmalloc2";

main :: () {
    print("version %\n", RPMALLOC_VERSION);
    assert(rp2_rpmalloc_initialize(null) == 0);

    block := rp2_rpmalloc(100);

    assert(block != null && rp2_rpmalloc_usable_size(block) >= 100);
    rp2_rpfree(block);

    // A block over 2 MiB that is freed before its heap is released, and a heap used again: two of the patch's fixes.
    heap := rp2_rpmalloc_heap_acquire();
    huge := rp2_rpmalloc_heap_alloc(heap, 4 * 1024 * 1024);

    assert(huge != null);
    rp2_rpmalloc_heap_free(heap, huge);
    rp2_rpmalloc_heap_free_all(heap);
    rp2_rpmalloc_heap_release(heap);
    assert(rp2_rpmalloc_heap_acquire() == heap);

    // The library counts, and the records are its size.
    global: rpmalloc_global_statistics_t;

    rp2_rpmalloc_global_statistics(*global);
    assert(global.heap_count >= 1);

    rp2_rpmalloc_heap_release(heap);
    rp2_rpmalloc_finalize();

    print("ok\n");
}
