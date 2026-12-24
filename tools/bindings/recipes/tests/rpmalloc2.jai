// Run by tools/bindings/recipe_tests.py for each tested version of the `rpmalloc2` recipe.

#import "Basic";
#import "Extensions/Bindings/Rpmalloc2";

main :: () {
    print("version %\n", RPMALLOC_VERSION);
    assert(rpmalloc_initialize(null) == 0);

    block := rpmalloc(100);

    assert(block != null && rpmalloc_usable_size(block) >= 100);
    rpfree(block);

    // A block over 2 MiB that is freed before its heap is released, and a heap used again: two of the patch's fixes.
    heap := rpmalloc_heap_acquire();
    huge := rpmalloc_heap_alloc(heap, 4 * 1024 * 1024);

    assert(huge != null);
    rpmalloc_heap_free(heap, huge);
    rpmalloc_heap_free_all(heap);
    rpmalloc_heap_release(heap);
    assert(rpmalloc_heap_acquire() == heap);

    // The library counts, and the records are its size.
    global: rpmalloc_global_statistics_t;

    rpmalloc_global_statistics(*global);
    assert(global.heap_count >= 1);

    rpmalloc_heap_release(heap);
    rpmalloc_finalize();

    print("ok\n");
}
