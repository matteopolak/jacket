// What a piece of code allocates, counted, for programs that are not run by the test runner: a plain `main` that checks
// ownership. `tally_proc` passes every request to the default allocator and counts it in a `Tally`.

// Counts kept by `tally_proc`: the blocks not freed yet, every block allocated, and the largest size asked for.
Tally :: struct {
    outstanding: s64;
    allocations: s64;
    largest: s64;
}

// An allocator procedure that counts into the `Tally` given as its data. A block counts when it is allocated, or resized
// from nothing, and stops counting when it is freed; a failed request counts nothing.
//
// ```jai
// #import "Extensions/Testing";
//
// tally: Tally;
//
// {
//     push_allocator(tally_proc, *tally);
//     block := alloc(64);
//     assert(tally.outstanding == 1 && tally.largest == 64);
//     free(block);
// }
//
// assert(tally.outstanding == 0 && tally.allocations == 1);
// ```
tally_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    tally := cast(*Tally) data;
    backing := context.default_allocator;
    result := backing.proc(mode, size, old_size, old_memory, backing.data);

    if (mode == .ALLOCATE || mode == .RESIZE) && result {
        if mode == .ALLOCATE || !old_memory {
            tally.outstanding += 1;
            tally.allocations += 1;
        }

        if size > tally.largest tally.largest = size;
    } else if mode == .FREE && old_memory {
        tally.outstanding -= 1;
    }

    return result;
}
