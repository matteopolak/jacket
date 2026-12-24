// Ours: the memory debugger forgets what an arena takes back, so reusing its memory is not a duplicate allocation.
#import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);
#import "Extensions/Allocators";

live :: () -> s64 {
    report := D.make_leak_report(for_visualizer = true);

    defer D.deinit(*report);
    count: s64;

    for summary: report.sorted_summaries count += summary.count;

    return count;
}

main :: () {
    base := live();

    stack: Stack_Allocator;

    assert(init(*stack, 4096));
    D.alloc(64,, as_allocator(*stack));
    point := mark(*stack);

    D.alloc(64,, as_allocator(*stack));
    D.alloc(64,, as_allocator(*stack));
    rewind(*stack, point);
    assert(live() == base + 1);
    block := D.alloc(64,, as_allocator(*stack));

    free(*stack, block);
    D.alloc(64,, as_allocator(*stack));
    reset(*stack);
    assert(live() == base);
    D.alloc(64,, as_allocator(*stack));
    free(*stack);
    assert(live() == base);

    objects: Object_Pool(s64);

    assert(init(*objects, 4));
    object := cast(*s64) D.alloc(8,, as_allocator(*objects));

    free(*objects, object);
    D.alloc(8,, as_allocator(*objects));
    reset(*objects);
    assert(live() == base);
    D.alloc(8,, as_allocator(*objects));
    free(*objects);
    assert(live() == base);

    storage: [4096] u8;
    tlsf: Tlsf;

    assert(init_in_memory(*tlsf, storage.data, storage.count));
    first := D.alloc(64,, as_allocator(*tlsf));

    free(*tlsf, first);
    second := D.alloc(64,, as_allocator(*tlsf));

    D.alloc(64,, as_allocator(*tlsf)); // the block after `second`, so it has to move
    moved := resize(*tlsf, second, 512);

    assert(moved != second);
    D.alloc(64,, as_allocator(*tlsf));
    free(*tlsf);
    assert(live() == base);
    assert(init_in_memory(*tlsf, storage.data, storage.count));
    D.alloc(64,, as_allocator(*tlsf));
    free(*tlsf);
    print("ok\n");
}

//= stdout
//| ok
