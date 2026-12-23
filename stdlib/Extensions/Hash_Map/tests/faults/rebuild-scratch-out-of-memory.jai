// Ours: a large rebuild needs scratch memory as well as the new table, and reports not getting it
// test: should_fail("hash map allocation failed")
Map :: #import "Extensions/Hash_Map";

// Refuses only the scratch block of a rebuild to 16384 slots: one byte for each group of 16.
refuse_scratch :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode == .ALLOCATE && size == 1024 return null;

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

main :: () {
    map: Map.Map(int, int);

    map.allocator = .{ refuse_scratch, null };

    for 1..10000 Map.insert(*map, it, it);
}

//= stdout
