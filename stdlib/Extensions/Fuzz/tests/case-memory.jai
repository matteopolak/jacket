// Ours: a case's unfreed allocations are released when it ends, and memory from before it is kept.
#import "Basic";
Fuzz :: #import "Extensions/Fuzz";

live: s64;
kept: [..] s64;
dropped: *u8;
dropped_text: string;

counting :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    base := context.default_allocator;

    if mode == .ALLOCATE || (mode == .RESIZE && !old_memory) live += 1;
    if mode == .FREE && old_memory live -= 1;

    return base.proc(mode, size, old_size, old_memory, base.data);
}

// Drops one allocation, one string and one grown array, and grows an array that outlives the case.
leaks :: (r: *Fuzz.Rng) {
    dropped = alloc(64);
    text := Fuzz.gen(r, string);

    dropped_text = copy_string(text);
    local: [..] s64;

    for 0..99 array_add(*local, it);
    for 0..99 array_add(*kept, it);
}

main :: () {
    context.allocator = .{ counting, null };
    kept.allocator = context.allocator;
    array_add(*kept, -1);

    before := live;

    status := Fuzz.run_cases(.[.{ name = "leaks", run = leaks }]);

    assert(status == 0);

    // What stays is the array from before the run and the runner's own bookkeeping, not a hundred cases' worth.
    assert(live - before < 8, "% allocations stayed", live - before);
    assert(kept.count == 1 + 100 * 100 && kept[0] == -1 && kept[kept.count - 1] == 99);
}

//= exit 0
