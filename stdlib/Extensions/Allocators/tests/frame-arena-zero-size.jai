// Ours: growing a zero-size block does not grow over the block that was allocated at the same address after it.
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    storage: [1024] u8;
    arena: Frame_Arena;

    init_in_memory(*arena, storage.data, storage.count);

    empty := cast(*u8) allocate(*arena, 0);
    next := cast(*u8) allocate(*arena, 16);

    memset(next, 0xbb, 16);
    grown := cast(*u8) resize(*arena, empty, 0, 32);

    memset(grown, 0xaa, 32);
    assert(grown != next && next[0] == 0xbb);

    // The latest block still grows where it is.
    assert(resize(*arena, grown, 32, 64) == grown);
    print("ok\n");
}

//= stdout
//| ok
