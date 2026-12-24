// Ours: `largest_free` is a size that `allocate` accepts, also when a bigger free block is out of its reach.
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    heap: Offset_Allocator;

    assert(init(*heap, 4096));
    defer free(*heap);

    // Two free blocks of one size class, the smaller freed last.
    first, _ := allocate(*heap, 1010);

    allocate(*heap, 16);
    second, _ := allocate(*heap, 992);

    allocate(*heap, 16);
    allocate(*heap, 4096 - 1010 - 992 - 32);
    free(*heap, first);
    free(*heap, second);

    stats := statistics(*heap);

    assert(stats.free == 2002 && stats.free_blocks == 2);

    _, larger := allocate(*heap, stats.largest_free + 1);
    _, fits := allocate(*heap, stats.largest_free);

    assert(fits && !larger, "largest_free %", stats.largest_free);
    print("ok\n");
}

//= stdout
//| ok
