// Ours: the memory debugger lets go of a block before a resize frees it, and keeps it when the resize fails.
#import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);

// Slot 0 is what `.ALLOCATE` hands out; a resize moves to slot 1. With `meanwhile`, the slot given up is handed out
// again before the resize returns, as another thread could do.
Slots :: struct {
    memory: [2][64] u8;
    meanwhile: bool;
    fail: bool;
    taken: *void;
}

slots_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    slots := cast(*Slots) data;

    if mode == .CAPS return cast(*void) cast(u64) (Allocator_Caps.FREE | .ACTUALLY_RESIZE);
    if mode == .ALLOCATE return slots.memory[0].data;

    if mode == .RESIZE {
        if slots.fail return null;
        if slots.meanwhile slots.taken = D.alloc(8,, .{ slots_proc, data });
        return slots.memory[1].data;
    }

    return null;
}

live :: () -> (count: s64, bytes: s64) {
    report := D.make_leak_report(for_visualizer = true);

    defer D.deinit(*report);
    count: s64;
    bytes: s64;

    for summary: report.sorted_summaries {
        count += summary.count;
        bytes += summary.bytes;
    }

    return count, bytes;
}

main :: () {
    slots: Slots;
    allocator := Allocator.{ slots_proc, *slots };
    base_count, base_bytes := live();
    first := D.alloc(16,, allocator);

    slots.fail = true;
    assert(D.realloc(first, 32, 16, allocator) == null);
    count, bytes := live();

    assert(count == base_count + 1 && bytes == base_bytes + 16);

    slots.fail = false;
    slots.meanwhile = true;
    second := D.realloc(first, 32, 16, allocator);

    count, bytes = live();
    assert(count == base_count + 2 && bytes == base_bytes + 40);

    D.free(second, allocator);
    D.free(slots.taken, allocator);
    count, bytes = live();
    assert(count == base_count && bytes == base_bytes);
    print("ok\n");
}

//= stdout
//| ok
