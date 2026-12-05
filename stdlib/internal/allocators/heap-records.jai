// The records the default heap allocator hands out. A heap is a pointer to a `Heap_Token`; the allocator keeps the rest of its
// bookkeeping elsewhere.

// Identifies one heap made with `.CREATE_HEAP`. Only `id`, `lock` and `next_heap` are set.
Heap_Token :: struct {
    lock: *void;
    id: s32;
    next_heap: *Heap_Token;
}

// What `heap_statistics` returns for one heap.
Heap_Counters :: struct {
    sizecache: s64;
    spancache: s64;
}

// What `global_statistics` returns for the whole allocator.
Allocator_Counters :: struct {
    mapped: s64;
    mapped_peak: s64;
    cached: s64;
    huge_alloc: s64;
    huge_alloc_peak: s64;
    mapped_total: s64;
    unmapped_total: s64;
}
