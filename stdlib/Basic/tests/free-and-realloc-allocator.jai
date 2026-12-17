// free and realloc take the allocator the memory belongs to; without it they use the context allocator.
#import "Basic";

Counter :: struct {
    underlying: Allocator;
    resizes: s64;
    frees: s64;
}

count_calls :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    counter := cast(*Counter) allocator_data;

    if mode == .RESIZE counter.resizes += 1;
    if mode == .FREE counter.frees += 1;

    return counter.underlying.proc(mode, requested_size, old_size, old_memory, counter.underlying.data);
}

main :: () {
    counter := Counter.{ underlying = context.allocator };
    counted := Allocator.{ count_calls, *counter };

    memory := cast(*u8) alloc(8, counted);

    memory[0] = 9;
    memory = cast(*u8) realloc(memory, 64, 8, counted);

    assert(counter.resizes == 1 && memory[0] == 9);
    free(memory, counted);
    assert(counter.frees == 1);

    plain := cast(*u8) alloc(8);

    plain = cast(*u8) realloc(plain, 16, 8);
    free(plain);
    assert(counter.resizes == 1 && counter.frees == 1);
    print("ok\n");
}

// Cites: [@isomorphic-tech/jai-tree-sitter, tests/test.jai:23]
//= stdout
//| ok
