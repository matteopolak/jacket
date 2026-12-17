// test: skip_on(.WASM, reason = "rpmalloc has no wasm build")
// rpmalloc advertises IS_THIS_YOURS and answers it from the address ranges it mapped: its own blocks (small, large
// and huge) are yours, and a stack variable, a global, a C allocation and a wild address are not, without any of
// them being read.
#import "Basic";
R :: #import "rpmalloc";

global_value: s64;

main :: () {
    allocator := Allocator.{ R.rpmalloc_allocator_proc, null };

    allocator.proc(.STARTUP, 0, 0, null, null);

    caps, name := get_capabilities(allocator);

    assert((caps & .IS_THIS_YOURS) != 0 && name.count > 0);

    small := alloc(24, allocator = allocator);
    large := alloc(100_000, allocator = allocator);
    huge := alloc(300_000_000, allocator = allocator);
    local: s64;
    foreign := alloc(64);

    for pointer: *void.[small, large, huge, small + 8, huge + 150_000_000] {
        assert(cast(bool) allocator.proc(.IS_THIS_YOURS, 0, 0, pointer, allocator.data));
    }

    for pointer: *void.[*local, *global_value, foreign, null, cast(*void) 8, cast(*void) 0xdead_0000_0000] {
        assert(!cast(bool) allocator.proc(.IS_THIS_YOURS, 0, 0, pointer, allocator.data));
    }

    allocator.proc(.FREE, 0, 0, huge, allocator.data);
    assert(!cast(bool) allocator.proc(.IS_THIS_YOURS, 0, 0, huge, allocator.data));
    allocator.proc(.FREE, 0, 0, small, allocator.data);
    allocator.proc(.FREE, 0, 0, large, allocator.data);
    free(foreign);
    allocator.proc(.SHUTDOWN, 0, 0, null, null);
    print("ok\n");
}

// Cites: [@jblow-stream-2023-12-18-game-n-compiler, 1:08:03]
//= stdout
//| ok
