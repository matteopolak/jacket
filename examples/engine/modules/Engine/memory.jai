// Memory: a counting wrapper around the heap, and per-frame arenas.
//
// The engine runs with `context.allocator` set to a `Counting_Allocator` over the real heap, so the
// profiler can show heap allocations per frame (the goal in steady state is zero) and tests can
// assert it. Data that lives for one frame (render lists, debug lines, query scratch) comes from
// `frame_allocator()`, a `Double_Frame_Arena`: allocation is a pointer bump, the previous frame's
// data stays valid for one more frame, and `next_frame` frees everything at once.

// Heap traffic since the counters were last reset.
Memory_Counters :: struct {
    allocations: s64;
    frees: s64;
    resizes: s64;
    bytes_allocated: s64;
    live_bytes: s64; // allocated minus freed, as far as sizes are known
}

// An allocator that forwards to another and counts what passes through. Safe to share between
// threads: the counters are atomic.
//
// ```jai
// counting: Counting_Allocator;
// counting.backing = context.allocator;
// {
//     push_allocator(as_allocator(*counting));
//     a: [..] int;
//     array_add(*a, 1);
//     array_free(a);
// }
// assert(counting.counters.allocations == 1 && counting.counters.frees == 1);
// ```
Counting_Allocator :: struct {
    backing: Allocator;
    counters: Memory_Counters;
}

// The `Allocator` that counts into `counting`.
as_allocator :: (counting: *Counting_Allocator) -> Allocator {
    return .{ counting_allocator_proc, counting };
}

// Clears the counters (live bytes are kept: they describe the heap, not the interval).
reset_counters :: (counting: *Counting_Allocator) {
    live := counting.counters.live_bytes;
    counting.counters = .{ live_bytes = live };
}

counting_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    counting := cast(*Counting_Allocator) allocator_data;
    c := *counting.counters;

    if mode == {
        case .ALLOCATE;
            atomic_add(*c.allocations, 1);
            atomic_add(*c.bytes_allocated, requested_size);
            atomic_add(*c.live_bytes, requested_size);
        case .RESIZE;
            // Growing nothing is how arrays make their first block: that is an allocation.
            if old_memory atomic_add(*c.resizes, 1);
            else atomic_add(*c.allocations, 1);

            atomic_add(*c.bytes_allocated, requested_size);
            atomic_add(*c.live_bytes, requested_size - old_size);
        case .FREE;
            if old_memory atomic_add(*c.frees, 1);

            atomic_add(*c.live_bytes, -old_size);
        case;
            // The other modes allocate nothing, so they count nothing.
    }

    return counting.backing.proc(mode, requested_size, old_size, old_memory, counting.backing.data);
}

// The engine's memory: the counted heap and the frame arenas.
Engine_Memory :: struct {
    heap: Counting_Allocator;
    frames: Arena.Double_Frame_Arena;
    frame_capacity: s64 = 32 * 1024 * 1024;
    overflowed: s64; // frame allocations that did not fit and went to the heap
    ready: bool;
}

// Sets up the counted heap over `context.allocator` and the frame arenas.
init :: (memory: *Engine_Memory) {
    if memory.ready return;

    memory.heap.backing = context.allocator;
    Arena.init(*memory.frames, memory.frame_capacity, memory.heap.backing);
    memory.ready = true;
}

// Releases the frame arenas.
fini :: (memory: *Engine_Memory) {
    if !memory.ready return;

    Arena.free(*memory.frames);
    memory.ready = false;
}

// Swaps the frame arenas: the frame before last's data is gone, the last frame's stays readable.
next_frame :: (memory: *Engine_Memory) {
    Arena.next_frame(*memory.frames);
}

// An allocator for data that lives until the end of the next frame. Falls back to the heap (and
// counts the overflow) when the arena is full, so a big frame degrades instead of failing.
//
// ```jai
// memory: Engine_Memory;
// memory.frame_capacity = 4096;
// init(*memory);
// defer fini(*memory);
// lines: [..] float;
// lines.allocator = frame_allocator(*memory);
// for 0..99 array_add(*lines, 1);
// next_frame(*memory);
// assert(memory.overflowed == 0);
// ```
frame_allocator :: (memory: *Engine_Memory) -> Allocator {
    return .{ frame_allocator_proc, memory };
}

// Bytes the frame arenas hold now and their high-water mark.
frame_usage :: (memory: *Engine_Memory) -> used: s64, high_water: s64 {
    s := Arena.statistics(Arena.current(*memory.frames));
    return s.used, s.high_water;
}

frame_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    memory := cast(*Engine_Memory) allocator_data;
    arena := Arena.as_allocator(*memory.frames);

    if mode == .FREE {
        if old_memory && !Arena.owns(*memory.frames, old_memory) return memory.heap.backing.proc(mode, requested_size, old_size, old_memory, memory.heap.backing.data);
        return null;
    }

    if mode == .RESIZE && old_memory && !Arena.owns(*memory.frames, old_memory) {
        return memory.heap.backing.proc(mode, requested_size, old_size, old_memory, memory.heap.backing.data);
    }

    result := arena.proc(mode, requested_size, old_size, old_memory, arena.data);
    if result || mode == .STARTUP || mode == .SHUTDOWN || mode == .THREAD_START || mode == .THREAD_STOP || mode == .CAPS || mode == .IS_THIS_YOURS return result;

    // The arena is full: take it from the heap and count it, so the profiler can say so.
    memory.overflowed += 1;

    if mode == .RESIZE {
        moved := memory.heap.backing.proc(.ALLOCATE, requested_size, 0, null, memory.heap.backing.data);
        if moved && old_memory memcpy(moved, old_memory, min(old_size, requested_size));
        return moved;
    }

    return memory.heap.backing.proc(mode, requested_size, old_size, old_memory, memory.heap.backing.data);
}

#scope_file

Arena :: #import "Extensions/Allocators";
