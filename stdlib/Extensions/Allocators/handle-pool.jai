// A reference to an item in a `Handle_Pool(T)`. It is a small value to store and copy, and a handle to a released item is
// recognised as stale instead of reaching whatever took its place. A zeroed handle never refers to an item.
Handle :: struct($T: Type) {
    index: u32; // the slot the item was given
    generation: u32; // which use of that slot; it changes every time the slot's item is released
}

// A fixed number of items of type `T`, found through `Handle(T)`s rather than pointers. Keep it at a fixed address
// after `init`. A zeroed pool is not ready: call `init` or `init_in_memory`.
//
// The items sit next to each other in one array, so a loop over `items` touches only live items, in memory order. Releasing
// an item moves the last one into its place. Handles stay valid through that move, pointers do not: a pointer from
// `get` or `add` is good until the next `release` or `reset`, so keep handles across frames and pointers within one.
//
// Each slot counts how many items it has held. A slot whose count would pass `generation_limit` is retired and never
// used again, so a stale handle can not become valid by the count wrapping around. The default limit makes that take
// more than two billion uses of one slot, so the capacity a pool loses to it is tiny.
Handle_Pool :: struct($T: Type) {
    // Lower this before the first `add` to retire slots sooner; the default is the greatest `u32`. The generation of a
    // live item is always odd, so a limit is rounded down to an odd value.
    generation_limit: u32 = 0xffffffff;

    items: *T; // the live items, `count` of them
    slots: *Handle_Slot;
    owners: *u32; // the slot of each live item
    capacity: s64;
    count: s64;
    high_water: s64;
    retired: s64;
    fresh: s64; // slots from this index on were never used
    free_head: s64 = -1; // the newest slot with no item, which links to the one before it

    owned_memory: *void;
    backing: Allocator;
}

// What a handle pool holds right now.
Handle_Pool_Statistics :: struct {
    capacity: s64; // slots, retired ones included
    count: s64; // live items
    high_water: s64; // the most `count` has reached since `init`
    retired: s64; // slots that reached their generation limit and are no longer used
}

// Whether two handles are the same reference.
operator == :: (a: Handle($T), b: Handle(T)) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

// Whether `handle` is the null handle, the zeroed one that `add` returns when the pool is full. No pool ever hands out a
// null handle, but a handle that is not null may be stale.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 1));
// defer free(*pool);
//
// first, _ := add(*pool, 1);
// second, _ := add(*pool, 2);
// assert(!is_null(first) && is_null(second));
// ```
is_null :: (handle: Handle($T)) -> bool {
    return handle.generation == 0;
}

// The slot's use count and where its item is, or, with no item, the next slot with none.
Handle_Slot :: struct {
    generation: u32; // odd while the slot holds an item, even otherwise, and 0 for good once retired
    link: u32;
}

// Takes room for `capacity` items from `backing`, which `free` gives back. Returns false when `capacity` is not positive
// or at least 2^32 - 1, or the backing allocator fails.
//
// The capacity is fixed: `add` returns a null handle when it is used up, and items never move on `add`.
//
// ```jai
// Entity :: struct {
//     name: string;
//     health: s32;
// }
//
// entities: Handle_Pool(Entity);
// assert(init(*entities, 1024));
// defer free(*entities);
// ```
init :: (pool: *Handle_Pool($T), capacity: s64, backing := context.allocator) -> bool {
    #assert align_of(T) <= BLOCK_ALIGNMENT "a pool's items are aligned to 16 bytes, less than this type needs";
    assert(pool.owned_memory == null && pool.items == null, "handle pool is already initialized");
    if capacity <= 0 || capacity >= NO_SLOT return false;

    bytes := layout_bytes(capacity, size_of(T)) + BLOCK_ALIGNMENT - 1;
    memory := backing.proc(.ALLOCATE, bytes, 0, null, backing.data);

    if !memory return false;

    setup(pool, memory, bytes, capacity);
    pool.owned_memory = memory;
    pool.backing = backing;

    return true;
}

// Uses `memory`, which the caller keeps owning, for as many items as fit, and returns how many that is. Zero means the
// memory is too small for one item.
//
// ```jai
// storage: [4096] u8;
// pool: Handle_Pool(s64);
// capacity := init_in_memory(*pool, storage.data, storage.count);
// assert(capacity > 100);
// ```
init_in_memory :: (pool: *Handle_Pool($T), memory: *void, bytes: s64) -> s64 {
    #assert align_of(T) <= BLOCK_ALIGNMENT "a pool's items are aligned to 16 bytes, less than this type needs";
    assert(pool.owned_memory == null && pool.items == null, "handle pool is already initialized");
    if memory == null || bytes <= 0 return 0;

    setup(pool, memory, bytes, NO_SLOT - 1);

    if pool.capacity == 0 pool.* = .{ generation_limit = pool.generation_limit };

    return pool.capacity;
}

// Returns the block taken by `init`. Every handle and pointer becomes invalid.
//
// ```jai
// pool: Handle_Pool(s64);
// assert(init(*pool, 16));
// free(*pool);
// ```
free :: (pool: *Handle_Pool($T)) {
    if pool.owned_memory pool.backing.proc(.FREE, 0, 0, pool.owned_memory, pool.backing.data);
    pool.* = .{};
}

// Stores `value` and returns a handle to it and a pointer for filling it in. When no slot is left, the handle is null (a
// zeroed `Handle`) and so is the pointer. The pointer lasts until the next `release` or `reset`.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 2));
// defer free(*pool);
//
// first, item := add(*pool, 10);
// assert(item.* == 10);
// second, _ := add(*pool, 20);
// third, _ := add(*pool, 30);
// assert(is_null(third)); // full
// ```
add :: (pool: *Handle_Pool($T), value: T) -> Handle(T), *T {
    index: s64;

    if pool.free_head >= 0 {
        index = pool.free_head;

        next := pool.slots[index].link;
        pool.free_head = ifx next == NO_SLOT then -1 else cast(s64) next;
    } else if pool.fresh < pool.capacity {
        index = pool.fresh;
        pool.fresh += 1;
        pool.slots[index] = .{ generation = 0, link = 0 };
    } else {
        return .{}, null;
    }

    slot := *pool.slots[index];
    slot.generation += 1; // from even (no item) to odd
    slot.link = cast(u32) pool.count;

    pool.owners[pool.count] = cast(u32) index;
    pool.items[pool.count] = value;
    item := *pool.items[pool.count];

    pool.count += 1;
    pool.high_water = max(pool.high_water, pool.count);

    return .{ cast(u32) index, slot.generation }, item;
}

// The item `handle` refers to, or null when the handle is null or was released. A handle belongs to the pool that made
// it; another pool cannot tell, and may return one of its own items for it. The pointer lasts until the next `release`
// or `reset`.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 4));
// defer free(*pool);
//
// handle, _ := add(*pool, 5);
// assert(get(*pool, handle).* == 5);
// release(*pool, handle);
// assert(get(*pool, handle) == null);
// ```
get :: (pool: *Handle_Pool($T), handle: Handle(T)) -> *T {
    position := find(pool, handle);
    if position < 0 return null;

    return *pool.items[position];
}

// Whether `handle` refers to an item now.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 4));
// defer free(*pool);
//
// handle, _ := add(*pool, 5);
// assert(contains(*pool, handle));
// assert(!contains(*pool, .{}));
// ```
contains :: (pool: *Handle_Pool($T), handle: Handle(T)) -> bool {
    return find(pool, handle) >= 0;
}

// Takes an item out of the pool, moving the last item into its place, and returns whether the handle referred to one. A
// stale or null handle does nothing. Every pointer into the pool may point at a different item afterwards.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 4));
// defer free(*pool);
//
// a, _ := add(*pool, 1);
// b, _ := add(*pool, 2);
// assert(release(*pool, a));
// assert(!release(*pool, a)); // already gone
// assert(get(*pool, b).* == 2); // b still works though it moved
// ```
release :: (pool: *Handle_Pool($T), handle: Handle(T)) -> bool {
    position := find(pool, handle);
    if position < 0 return false;

    last := pool.count - 1;

    if position != last {
        moved := pool.owners[last];

        pool.items[position] = pool.items[last];
        pool.owners[position] = moved;
        pool.slots[moved].link = cast(u32) position;
    }

    pool.count = last;
    release_slot(pool, handle.index);

    return true;
}

// Releases every item. All handles from before become stale.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 4));
// defer free(*pool);
//
// handle, _ := add(*pool, 1);
// reset(*pool);
// assert(!contains(*pool, handle));
// assert(statistics(*pool).count == 0);
// ```
reset :: (pool: *Handle_Pool($T)) {
    for 0..pool.count - 1 release_slot(pool, pool.owners[it]);
    pool.count = 0;
}

// The live items as a slice, for `for items(*pool)`. The order changes whenever an item is released. To release while
// looping, use `handle_at` to get each handle and go from the end.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 4));
// defer free(*pool);
//
// add(*pool, 1);
// add(*pool, 2);
// sum: s32;
// for items(*pool) sum += it;
// assert(sum == 3);
// ```
items :: (pool: *Handle_Pool($T)) -> [] T {
    view: [] T;
    view.data = pool.items;
    view.count = pool.count;
    return view;
}

// The handle of the item at `position` in `items`, from 0 up to but not including `statistics(pool).count`.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 4));
// defer free(*pool);
//
// added, _ := add(*pool, 7);
// assert(handle_at(*pool, 0) == added);
// ```
handle_at :: (pool: *Handle_Pool($T), position: s64) -> Handle(T) {
    assert(position >= 0 && position < pool.count, "no item at that position");

    index := pool.owners[position];
    return .{ index, pool.slots[index].generation };
}

// The pool's capacity and use.
//
// ```jai
// pool: Handle_Pool(s32);
// assert(init(*pool, 8));
// defer free(*pool);
//
// add(*pool, 1);
// stats := statistics(*pool);
// assert(stats.capacity == 8 && stats.count == 1 && stats.retired == 0);
// ```
statistics :: (pool: *Handle_Pool($T)) -> Handle_Pool_Statistics {
    return .{ pool.capacity, pool.count, pool.high_water, pool.retired };
}

#scope_file

#import "Basic";

BLOCK_ALIGNMENT :: 16;
NO_SLOT :: 0xffffffff;

// Bytes for `capacity` items: the items, then the slots, then the owner of each item.
layout_bytes :: (capacity: s64, item_size: s64) -> s64 {
    return round_up_8(capacity * item_size) + capacity * size_of(Handle_Slot) + capacity * size_of(u32);
}

round_up_8 :: (n: s64) -> s64 {
    return (n + 7) & ~7;
}

// Lays out up to `most` items and their slots in `memory`.
setup :: (pool: *Handle_Pool($T), memory: *void, bytes: s64, most: s64) {
    base := (cast(u64) memory + BLOCK_ALIGNMENT - 1) & ~cast(u64) (BLOCK_ALIGNMENT - 1);
    // Negative when the memory ends before its first aligned address.
    available := bytes - cast(s64) (base - cast(u64) memory);

    if available < 0 available = 0;

    item_size := size_of(T);
    count := min(available / (item_size + size_of(Handle_Slot) + size_of(u32)), most);

    while count > 0 && layout_bytes(count, item_size) > available count -= 1;

    limit := pool.generation_limit;

    pool.* = .{ capacity = count, generation_limit = limit };

    pool.items = cast(*T) base;
    pool.slots = cast(*Handle_Slot) (base + cast(u64) round_up_8(count * item_size));
    pool.owners = cast(*u32) (cast(*u8) pool.slots + count * size_of(Handle_Slot));
}

// The position of the item `handle` refers to, or -1.
find :: (pool: *Handle_Pool($T), handle: Handle(T)) -> s64 {
    if cast(s64) handle.index >= pool.fresh || (handle.generation & 1) == 0 return -1;

    slot := pool.slots[handle.index];
    if slot.generation != handle.generation return -1;

    return slot.link;
}

// Ends a slot's item: its generation moves on, or the slot retires when that would pass the limit.
release_slot :: (pool: *Handle_Pool($T), index: u32) {
    slot := *pool.slots[index];

    limit := max(pool.generation_limit, 1);

    if (limit & 1) == 0 limit -= 1;

    if slot.generation >= limit {
        slot.generation = 0;
        pool.retired += 1;
        return;
    }

    slot.generation += 1;
    slot.link = ifx pool.free_head < 0 then cast(u32) NO_SLOT else cast(u32) pool.free_head;
    pool.free_head = index;
}
