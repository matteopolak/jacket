// `Extensions/Allocators` allocates with the version the project adds, not the default one.

#import "Basic";
#import "Extensions/Allocators";

Library :: #import "Extensions/Bindings/Mimalloc";

main :: () {
    assert(Library.mi_version() == Library.MI_MALLOC_VERSION);

    block := alloc(100,, mimalloc_allocator);

    assert(Library.mi_is_in_heap_region(block));
    assert(usable_size(block) >= 100);
    free(block,, mimalloc_allocator);
    print("ok\n");
}

// Ours: checks our own recipes
