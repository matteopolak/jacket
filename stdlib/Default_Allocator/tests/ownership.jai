// test: only(.MACOS)
// The default allocator advertises IS_THIS_YOURS on macOS and answers it for any pointer: its own blocks (narrow,
// cache-line aligned and large) are yours; a stack variable, a global, null, a wild address and the inside of a block
// are not.
#import "Basic";
D :: #import "Default_Allocator";

global_value: s64;

main :: () {
    caps := cast(Allocator_Caps) cast(u64) D.allocator_proc(.CAPS, 0, 0, null, null);

    assert((caps & .IS_THIS_YOURS) != 0);

    sizes := s64.[1, 24, 64, 100, 5000, 3_000_000];
    blocks: [6] *void;

    for size, index: sizes {
        blocks[index] = D.allocator_proc(.ALLOCATE, size, 0, null, null);
        assert(blocks[index] != null);
    }

    local: [128] u8;

    for block: blocks assert(D.allocator_proc(.IS_THIS_YOURS, 0, 0, block, null) != null);

    for foreign: *void.[local.data, *global_value, local.data + 64, null, cast(*void) 8, cast(*void) 0xdead_0000_0000, cast(*void) (cast(*u8) blocks[3] + 8)] {
        assert(D.allocator_proc(.IS_THIS_YOURS, 0, 0, foreign, null) == null);
    }

    for size, index: sizes D.allocator_proc(.FREE, 0, size, blocks[index], null);

    assert(D.allocator_proc(.IS_THIS_YOURS, 0, 0, blocks[2], null) == null);
    print("ok\n");
}

// Cites: [@gmoshkin/log_viewer, main.jai:5380], [@nemoinfo/tensor, .old/tensor.jai:119]
//= stdout
//| ok
