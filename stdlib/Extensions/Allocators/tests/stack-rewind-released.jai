// Ours: a `rewind` that exposes blocks already released pops them too.
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    storage: [4096] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    a := allocate(*stack, 100);
    b := allocate(*stack, 100);
    point := mark(*stack);

    allocate(*stack, 100);
    free(*stack, b);
    rewind(*stack, point);
    assert(statistics(*stack).blocks == 1, "% blocks", statistics(*stack).blocks);
    free(*stack, a);
    assert(statistics(*stack).used == 0 && statistics(*stack).blocks == 0);
    print("ok\n");
}

//= stdout
//| ok
