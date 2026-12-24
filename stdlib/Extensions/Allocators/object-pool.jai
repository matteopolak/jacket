// A fixed number of equally sized slots of type `T`. Keep it at a fixed address while an `Allocator` refers to it. A
// zeroed pool is not ready: call `init` or `init_in_memory`.
//
// The pool never grows, so every object keeps its address until it is freed. Which slots are live is kept in a bitmap
// at the end of the block, so freeing a pointer twice, or one the pool did not hand out, is rejected.
Object_Pool :: struct($T: Type) {
    core: Slot_Pool;
}

// The state behind an `Object_Pool`. It is public only so the pool can hold it; use the pool's procedures.
Slot_Pool :: struct {
    memory: *u8; // the first slot
    slot_size: s64;
    capacity: s64;
    live_bits: *u64; // one bit per slot, after the last one
    free_head: s64 = -1; // the slot freed last, which holds the index of the one freed before it
    fresh: s64; // slots from this index on were never handed out
    live: s64;
    high_water: s64;

    owned_memory: *void;
    backing: Allocator;
}

// What a pool holds right now.
Pool_Statistics :: struct {
    capacity: s64;
    live: s64;
    high_water: s64; // the most `live` has reached since `init`
    slot_size: s64; // bytes per object, rounded up to a multiple of 8 and at least 8
}

// Takes room for `capacity` objects from `backing`, which `free` gives back. Returns false when `capacity` is not
// positive, is past 2^40, or the backing allocator fails.
//
// The pool has a fixed capacity and never reallocates: that keeps pointers stable and makes the memory use known up
// front. Size it with the most objects you expect, and read `high_water` from `statistics` to tune it.
//
// ```jai
// Particle :: struct {
//     x, y: float32;
//     life := 1.0;
// }
//
// particles: Object_Pool(Particle);
// assert(init(*particles, 1000));
// defer free(*particles);
// ```
init :: (pool: *Object_Pool($T), capacity: s64, backing := context.allocator) -> bool {
    #assert align_of(T) <= BLOCK_ALIGNMENT "a pool's items are aligned to 16 bytes, less than this type needs";
    assert(pool.core.memory == null, "object pool is already initialized");
    if capacity <= 0 || capacity > MAX_SLOTS return false;

    slot_size := slot_size_of(T);
    bytes := capacity * slot_size + bitmap_words(capacity) * 8 + BLOCK_ALIGNMENT - 1;
    memory := backing.proc(.ALLOCATE, bytes, 0, null, backing.data);

    if !memory return false;

    setup(*pool.core, memory, bytes, slot_size, capacity);
    pool.core.owned_memory = memory;
    pool.core.backing = backing;

    return true;
}

// Uses `memory`, which the caller keeps owning, for as many objects as fit, and returns how many that is. Zero means the
// memory is too small for one object.
//
// ```jai
// storage: [4096] u8;
// pool: Object_Pool(s64);
// capacity := init_in_memory(*pool, storage.data, storage.count);
// assert(capacity > 400);
// ```
init_in_memory :: (pool: *Object_Pool($T), memory: *void, bytes: s64) -> s64 {
    #assert align_of(T) <= BLOCK_ALIGNMENT "a pool's items are aligned to 16 bytes, less than this type needs";
    assert(pool.core.memory == null, "object pool is already initialized");
    if memory == null || bytes <= 0 return 0;

    setup(*pool.core, memory, bytes, slot_size_of(T), MAX_SLOTS);

    if pool.core.capacity == 0 pool.core = .{};

    return pool.core.capacity;
}

// Returns the block taken by `init`. Every object becomes invalid.
//
// ```jai
// pool: Object_Pool(s64);
// assert(init(*pool, 16));
// free(*pool);
// ```
free :: (pool: *Object_Pool($T)) {
    core := *pool.core;
    Debug_Context.allocator_released_everything(as_allocator(pool));
    if core.owned_memory core.backing.proc(.FREE, 0, 0, core.owned_memory, core.backing.data);
    core.* = .{};
}

// Returns a slot set to `T`'s defaults, or null when every slot is in use.
//
// ```jai
// pool: Object_Pool(s64);
// assert(init(*pool, 2));
// defer free(*pool);
//
// a := allocate(*pool);
// b := allocate(*pool);
// assert(a != null && b != null && a != b);
// assert(allocate(*pool) == null); // full
// ```
allocate :: (pool: *Object_Pool($T)) -> *T {
    object := cast(*T) take(*pool.core);
    if !object return null;

    value: T;

    object.* = value;

    return object;
}

// Gives a slot back for the next `allocate`. Returns false, changing nothing, for a pointer this pool does not
// hold live: one it never handed out, or one already freed. Null is ignored.
//
// ```jai
// pool: Object_Pool(s64);
// assert(init(*pool, 2));
// defer free(*pool);
//
// a := allocate(*pool);
// assert(free(*pool, a));
// assert(!free(*pool, a)); // already free
// assert(allocate(*pool) == a); // the slot comes straight back
// ```
free :: (pool: *Object_Pool($T), object: *T) -> bool {
    return give(*pool.core, object);
}

// Frees every object at once. The pool is as it was after `init`, apart from `high_water`.
//
// ```jai
// pool: Object_Pool(s64);
// assert(init(*pool, 4));
// defer free(*pool);
//
// allocate(*pool);
// allocate(*pool);
// reset(*pool);
// assert(statistics(*pool).live == 0);
// ```
reset :: (pool: *Object_Pool($T)) {
    core := *pool.core;
    if core.memory == null return;

    Debug_Context.allocator_released_everything(as_allocator(pool));
    memset(core.live_bits, 0, bitmap_words(core.capacity) * 8);
    core.free_head = -1;
    core.fresh = 0;
    core.live = 0;
}

// Whether `object` is a live slot of this pool.
//
// ```jai
// pool: Object_Pool(s64);
// assert(init(*pool, 4));
// defer free(*pool);
//
// a := allocate(*pool);
// assert(owns(*pool, a));
// free(*pool, a);
// assert(!owns(*pool, a));
// ```
owns :: (pool: *Object_Pool($T), object: *T) -> bool {
    index := slot_index(*pool.core, object);
    return index >= 0 && bit_is_set(*pool.core, index);
}

// The pool's capacity and use.
//
// ```jai
// pool: Object_Pool(s64);
// assert(init(*pool, 8));
// defer free(*pool);
//
// allocate(*pool);
// stats := statistics(*pool);
// assert(stats.capacity == 8 && stats.live == 1 && stats.slot_size == 8);
// ```
statistics :: (pool: *Object_Pool($T)) -> Pool_Statistics {
    core := *pool.core;
    return .{ core.capacity, core.live, core.high_water, core.slot_size };
}

// The pool as an allocator for `context.allocator`, for one size class: a request of up to `size_of(T)` bytes (rounded
// as `statistics` reports in `slot_size`) gets a slot, and a larger one fails with null. The memory is not cleared.
// Blocks are 8-byte aligned, or 16-byte aligned when the slot size is a multiple of 16. Resizing within the slot keeps
// the block; growing past it fails.
//
// ```jai
// Voice :: struct {
//     id: s64;
//     gain: float32;
// }
//
// pool: Object_Pool(Voice);
// assert(init(*pool, 32));
// defer free(*pool);
//
// context.allocator = as_allocator(*pool);
// voice := New(Voice);
// assert(voice != null && owns(*pool, voice));
// ```
as_allocator :: (pool: *Object_Pool($T)) -> Allocator {
    return .{ slot_pool_proc, *pool.core };
}

// The `Allocator_Proc` of a pool's slots. A request bigger than a slot, or one made while the pool is full, returns null.
//
// ```jai
// storage: [1024] u8;
// pool: Object_Pool(s64);
// init_in_memory(*pool, storage.data, storage.count);
// block := slot_pool_proc(.ALLOCATE, 8, 0, null, *pool.core);
// slot_pool_proc(.FREE, 0, 0, block, *pool.core);
// ```
slot_pool_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = CAPS_VERSION_STRING;
        }

        caps := Allocator_Caps.FREE | .ACTUALLY_RESIZE | .IS_THIS_YOURS;

        return cast(*void) cast(u64) caps;
    }

    core := cast(*Slot_Pool) allocator_data;

    assert(core != null, "the pool allocator needs its pool as data");

    if mode == .ALLOCATE {
        if requested_size < 0 || requested_size > core.slot_size return null;
        return take(core);
    }

    if mode == .RESIZE {
        if !old_memory return null;
        if requested_size < 0 || requested_size > core.slot_size return null;
        if !bit_is_set(core, slot_index(core, old_memory)) return null;
        return old_memory;
    }

    if mode == .FREE {
        give(core, old_memory);
        return null;
    }

    if mode == .IS_THIS_YOURS {
        index := slot_index(core, old_memory);
        if index >= 0 && bit_is_set(core, index) return cast(*void) 1;
        return null;
    }

    return null;
}

#scope_file

#import "Basic";
Debug_Context :: #import "internal/basic-context";

CAPS_VERSION_STRING :: "Extensions/Allocators.Object_Pool";
BLOCK_ALIGNMENT :: 16;
MAX_SLOTS :: 1 << 40;

// Bytes per slot: room for a free-list link, in whole words, so each slot is as aligned as its size allows.
slot_size_of :: ($T: Type) -> s64 {
    return (max(size_of(T), 8) + 7) & ~7;
}

bitmap_words :: (slots: s64) -> s64 {
    return (slots + 63) / 64;
}

// Lays out up to `max_slots` slots and their bitmap in `memory`.
setup :: (core: *Slot_Pool, memory: *void, bytes: s64, slot_size: s64, max_slots: s64) {
    base := (cast(u64) memory + BLOCK_ALIGNMENT - 1) & ~cast(u64) (BLOCK_ALIGNMENT - 1);
    // Negative when the memory ends before its first aligned address.
    available := bytes - cast(s64) (base - cast(u64) memory);

    if available < 0 available = 0;

    // The most slots whose bitmap still fits: n * slot_size + words(n) * 8 <= available.
    count := min((available * 64) / (64 * slot_size + 8), max_slots);
    while count > 0 && count * slot_size + bitmap_words(count) * 8 > available count -= 1;

    core.* = .{ memory = cast(*u8) base, slot_size = slot_size, capacity = count };
    core.live_bits = cast(*u64) (core.memory + count * slot_size);

    if count > 0 memset(core.live_bits, 0, bitmap_words(count) * 8);
}

// The index of the slot `memory` starts, or -1 for any other address.
slot_index :: (core: *Slot_Pool, memory: *void) -> s64 {
    if core.memory == null || memory == null return -1;

    offset := cast(*u8) memory - core.memory;

    if offset < 0 || offset >= core.fresh * core.slot_size || offset % core.slot_size != 0 return -1;
    return offset / core.slot_size;
}

slot_at :: (core: *Slot_Pool, index: s64) -> *void {
    return core.memory + index * core.slot_size;
}

bit_is_set :: (core: *Slot_Pool, index: s64) -> bool {
    if index < 0 return false;
    return (core.live_bits[index / 64] >> cast(u64) (index % 64)) & 1 != 0;
}

set_bit :: (core: *Slot_Pool, index: s64, value: bool) {
    mask := cast(u64) 1 << cast(u64) (index % 64);

    if value core.live_bits[index / 64] |= mask;
    else core.live_bits[index / 64] &= ~mask;
}

// The most recently freed slot, else a never-used one, else null.
take :: (core: *Slot_Pool) -> *void {
    index: s64;

    if core.free_head >= 0 {
        index = core.free_head;
        core.free_head = (cast(*s64) slot_at(core, index)).*;
    } else if core.fresh < core.capacity {
        index = core.fresh;
        core.fresh += 1;
    } else {
        return null;
    }

    set_bit(core, index, true);
    core.live += 1;
    core.high_water = max(core.high_water, core.live);

    return slot_at(core, index);
}

give :: (core: *Slot_Pool, memory: *void) -> bool {
    if memory == null return false;

    index := slot_index(core, memory);
    if index < 0 || !bit_is_set(core, index) return false;

    Debug_Context.allocator_released_range(.{ slot_pool_proc, core }, memory);
    set_bit(core, index, false);
    (cast(*s64) memory).* = core.free_head;
    core.free_head = index;
    core.live -= 1;

    return true;
}
