// alloc, NewArray and builder_to_string take the allocator to use; without it they use the context allocator.
#import "Basic";

Counter :: struct {
    underlying: Allocator;
    allocations: s64;
}

count_allocations :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    counter := cast(*Counter) allocator_data;

    if mode == .ALLOCATE counter.allocations += 1;

    return counter.underlying.proc(mode, requested_size, old_size, old_memory, counter.underlying.data);
}

main :: () {
    counter := Counter.{ underlying = context.allocator };
    counted := Allocator.{ count_allocations, *counter };

    memory := alloc(16, allocator = counted);

    assert(counter.allocations == 1 && memory != null);
    free(memory);

    numbers, base := NewArray(4, s32, allocator = counted);

    assert(counter.allocations == 2 && numbers.count == 4 && numbers[3] == 0);
    free(base);

    aligned, aligned_base := NewArray(3, s64, alignment = 32, allocator = counted);

    assert(counter.allocations == 3 && cast(u64) aligned.data % 32 == 0);
    free(aligned_base);

    builder: String_Builder;

    append(*builder, "text");
    text := builder_to_string(*builder, allocator = counted);

    assert(counter.allocations == 4 && text == "text");
    free(text);

    other: String_Builder;

    append(*other, "more");
    kept := builder_to_string(*other, do_reset = false, allocator = counted);

    assert(counter.allocations == 5 && kept == "more" && builder_string_length(*other) == 4);
    free(kept);
    free_buffers(*other);

    plain: String_Builder;

    append(*plain, "plain");
    from_context := builder_to_string(*plain);

    assert(counter.allocations == 5 && from_context == "plain");
    free(from_context);

    stale := alloc(8);

    assert(counter.allocations == 5);
    free(stale);

    print("ok\n");
}

// Cites: [@corruptmemory/jai-wayland, src/xml.jai:265], [@mimhufford/adventofcode, 2015/06.jai:4]
//= stdout
//| ok
