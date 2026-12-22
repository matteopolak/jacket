// Divides a range of `size` bytes, such as a vertex, uniform or staging buffer on the GPU, into sub-ranges and hands out
// their offsets. Keep it at a fixed address after `init`. A zeroed allocator is not ready: call `init` or
// `init_in_memory`.
//
// The range itself is never read or written, so it can be memory the CPU can not address. All bookkeeping lives in a
// separate table of blocks, one per allocated or free stretch, and it is never touched on the range. It is a two-level
// segregated fit like `Tlsf`, over offsets: `allocate` and `free` take constant time, whatever the buffer holds, and
// neighbouring free blocks merge on `free`.
//
// The table has a fixed number of blocks (`max_blocks`). Every live allocation can have a free block next to it, so a
// buffer with N live allocations may need up to 2N + 1 blocks. When the table is full, `allocate` fails like it does
// when the range is full.
Offset_Allocator :: struct {
    size: s64; // the length of the range
    blocks: *Offset_Block;
    block_capacity: s64;
    fresh_blocks: s64; // blocks from this index on were never used
    spare_head: s32 = NONE; // blocks that were used and are free again, linked through `next_free`
    spare_count: s64;
    generation_floor: u64; // where the use count of a block starts, raised by `reset` so old ranges stay stale

    used: s64; // bytes in live allocations
    allocation_count: s64;
    high_water: s64;
    first_level: u64; // which rows of `free_heads` have a free block
    second_level: [FIRST_LEVELS] u16;
    free_heads: [BINS] s32;

    owned_memory: *void;
    backing: Allocator;
}

// A live allocation, as `allocate` returns it. Pass it to `free`; the other fields are for you.
Offset_Range :: struct {
    offset: s64; // where the range starts, a multiple of the alignment asked for
    size: s64; // the size asked for
    block: s32 = NONE; // which block holds it, which `free` checks
    generation: u64; // the use of that block, so freeing a range twice is caught
}

// What an offset allocator holds right now.
Offset_Statistics :: struct {
    size: s64;
    used: s64; // bytes in live allocations
    free: s64; // the rest, split among `free_blocks`
    largest_free: s64; // the biggest request without alignment that would succeed
    allocations: s64;
    free_blocks: s64;
    high_water: s64; // the most `used` has reached since `init`
    blocks_used: s64; // how many of the table's blocks are in use
    blocks_capacity: s64;
}

// The bookkeeping for one stretch of the range. It is public only so the allocator can hold a table of them.
Offset_Block :: struct {
    offset: s64;
    size: s64;
    previous: s32; // the block before this one in the range
    next: s32;
    previous_free: s32; // in the list of free blocks of the same size class
    next_free: s32;
    generation: u64; // how many times the block has been allocated, counting from the last reset
    state: u32;
}

// Takes a table of `max_blocks` blocks from `backing`, which `free` gives back, and starts with the whole range free.
// Returns false when `size` or `max_blocks` is not positive, `size` is past 2^60, or the backing allocator fails.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 64 * 1024 * 1024)); // a 64 MiB vertex buffer
// defer free(*heap);
// ```
init :: (heap: *Offset_Allocator, size: s64, max_blocks := 4096, backing := context.allocator) -> bool {
    assert(heap.blocks == null, "offset allocator is already initialized");
    if size <= 0 || size > MAX_SIZE || max_blocks <= 0 || max_blocks > MAX_BLOCKS return false;

    bytes := max_blocks * size_of(Offset_Block);
    memory := backing.proc(.ALLOCATE, bytes, 0, null, backing.data);

    if !memory return false;

    setup(heap, size, memory, max_blocks);
    heap.owned_memory = memory;
    heap.backing = backing;

    return true;
}

// Uses `memory`, which the caller keeps owning, as the table of blocks. It holds `bytes / size_of(Offset_Block)` blocks,
// which is at least 3 for any useful allocator. Returns false when `size` is not positive or past 2^60, or `memory`
// is too small for one block.
//
// ```jai
// table: [64] Offset_Block;
// heap: Offset_Allocator;
// assert(init_in_memory(*heap, 1 << 20, table.data, table.count * size_of(Offset_Block)));
// ```
init_in_memory :: (heap: *Offset_Allocator, size: s64, memory: *void, bytes: s64) -> bool {
    assert(heap.blocks == null, "offset allocator is already initialized");
    if size <= 0 || size > MAX_SIZE || memory == null return false;

    // The table is read as blocks, so it starts at an address a block can sit at.
    start := (cast(u64) memory + 7) & ~cast(u64) 7;
    usable := cast(s64) (cast(u64) memory + cast(u64) max(bytes, 0)) - cast(s64) start;
    count := min(usable / size_of(Offset_Block), MAX_BLOCKS);

    if count <= 0 return false;

    setup(heap, size, cast(*void) start, count);

    return true;
}

// Releases the table taken by `init`. Every range becomes invalid. The managed range itself is not the allocator's to
// release.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 1 << 20));
// free(*heap);
// ```
free :: (heap: *Offset_Allocator) {
    if heap.owned_memory heap.backing.proc(.FREE, 0, 0, heap.owned_memory, heap.backing.data);
    heap.* = .{};
}

// Reserves `size` bytes whose offset is a multiple of `alignment`, a power of two, and returns the range with true. When
// no free stretch of the range is large enough (or the table of blocks is full), it returns false and a range that
// `free` ignores. Returns false for a size that is not positive.
//
// A request is searched in the size class above its own, so a block that is barely big enough can be missed while
// others are free; the first block of the request's own class is also tried, so asking for the whole of an empty range
// always works.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 1 << 20));
// defer free(*heap);
//
// mesh, ok := allocate(*heap, 4096, 256); // a mesh's vertices, aligned for the GPU
// assert(ok && mesh.offset % 256 == 0 && mesh.size == 4096);
// ```
allocate :: (heap: *Offset_Allocator, size: s64, alignment := 1) -> Offset_Range, bool {
    assert(alignment > 0 && (alignment & (alignment - 1)) == 0, "alignment must be a power of two");
    if size <= 0 || size > heap.size || heap.blocks == null return .{}, false;

    block := find_block(heap, size, alignment);
    if block == NONE return .{}, false;

    chosen := *heap.blocks[block];
    start := align_up(chosen.offset, alignment);
    lead := start - chosen.offset;
    tail := chosen.offset + chosen.size - (start + size);

    extra: s64;

    if lead > 0 extra += 1;
    if tail > 0 extra += 1;
    if extra > available_blocks(heap) return .{}, false;

    remove_free(heap, block);

    if lead > 0 {
        before := take_block(heap);
        split_before(heap, before, block, lead);
        insert_free(heap, before);
    }

    if tail > 0 {
        after := take_block(heap);
        split_after(heap, after, block, size, tail);
        insert_free(heap, after);
    }

    chosen.offset = start;
    chosen.size = size;
    chosen.state = USED;
    chosen.generation += 1;

    heap.used += size;
    heap.allocation_count += 1;
    heap.high_water = max(heap.high_water, heap.used);

    return .{ start, size, block, chosen.generation }, true;
}

// Gives a range back and merges it with free neighbours. Returns false, changing nothing, for a range that is not live:
// one already freed, or the failed range `allocate` returns. A range belongs to the allocator that made it; another
// allocator cannot tell, and may free a range of its own for it.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 1 << 20));
// defer free(*heap);
//
// mesh, _ := allocate(*heap, 4096);
// assert(free(*heap, mesh));
// assert(!free(*heap, mesh)); // already free
// assert(statistics(*heap).free_blocks == 1); // merged back into one
// ```
free :: (heap: *Offset_Allocator, range: Offset_Range) -> bool {
    if range.block < 0 || range.block >= heap.fresh_blocks return false;

    block := *heap.blocks[range.block];

    if block.state != USED || block.generation != range.generation || block.offset != range.offset || block.size != range.size return false;

    heap.used -= block.size;
    heap.allocation_count -= 1;

    index := range.block;

    block.state = FREE;

    // Merge with the free block before, then the one after, into one.
    if block.previous != NONE && heap.blocks[block.previous].state == FREE {
        previous := block.previous;

        remove_free(heap, previous);
        merge(heap, previous, index);
        index = previous;
    }

    after := heap.blocks[index].next;

    if after != NONE && heap.blocks[after].state == FREE {
        remove_free(heap, after);
        merge(heap, index, after);
    }

    insert_free(heap, index);

    return true;
}

// Frees every range at once. Ranges from before become invalid, and freeing one returns false.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 1 << 20));
// defer free(*heap);
//
// mesh, _ := allocate(*heap, 4096);
// reset(*heap);
// assert(!free(*heap, mesh));
// assert(statistics(*heap).used == 0);
// ```
reset :: (heap: *Offset_Allocator) {
    if heap.blocks == null return;

    highest := heap.generation_floor;
    for 0..heap.fresh_blocks - 1 highest = max(highest, heap.blocks[it].generation);

    setup(heap, heap.size, heap.blocks, heap.block_capacity, highest);
}

// The allocator's use. It walks the free blocks, so it is not constant time.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 1000));
// defer free(*heap);
//
// allocate(*heap, 300);
// stats := statistics(*heap);
// assert(stats.used == 300 && stats.free == 700 && stats.largest_free == 700);
// ```
statistics :: (heap: *Offset_Allocator) -> Offset_Statistics {
    stats: Offset_Statistics;

    stats.size = heap.size;
    stats.used = heap.used;
    stats.free = heap.size - heap.used;
    stats.allocations = heap.allocation_count;
    stats.high_water = heap.high_water;
    stats.blocks_used = heap.fresh_blocks - heap.spare_count;
    stats.blocks_capacity = heap.block_capacity;

    for bin: 0..BINS - 1 {
        block := heap.free_heads[bin];

        // `allocate` looks only at the first block of a size class, and higher bins hold larger blocks.
        if block != NONE stats.largest_free = heap.blocks[block].size;

        while block != NONE {
            stats.free_blocks += 1;
            block = heap.blocks[block].next_free;
        }
    }

    return stats;
}

// Checks that the blocks tile the range in order, that no two free blocks touch, that the lists of free blocks match the
// blocks, and that the totals add up. It is meant for tests.
//
// ```jai
// heap: Offset_Allocator;
// assert(init(*heap, 1 << 20));
// defer free(*heap);
//
// allocate(*heap, 100, 16);
// assert(check(*heap));
// ```
check :: (heap: *Offset_Allocator) -> bool {
    if heap.blocks == null return true;

    // Walk the range from offset 0.
    first := NONE;

    for 0..heap.fresh_blocks - 1 {
        block := heap.blocks[it];
        if block.state != UNUSED && block.previous == NONE {
            if first != NONE return false; // two starts
            first = cast(s32) it;
        }
    }

    if first == NONE return false;

    position: s64;
    used: s64;
    allocations: s64;
    free_blocks: s64;
    in_range: s64;
    previous := NONE;
    previous_free := false;
    index := first;

    while index != NONE {
        block := heap.blocks[index];

        if block.state == UNUSED || block.offset != position || block.size <= 0 || block.previous != previous return false;

        if block.state == USED {
            used += block.size;
            allocations += 1;
            previous_free = false;
        } else {
            if previous_free return false; // free neighbours should have merged
            previous_free = true;
            free_blocks += 1;
        }

        position += block.size;
        in_range += 1;
        previous = index;
        index = block.next;

        if in_range > heap.fresh_blocks return false; // a cycle
    }

    if position != heap.size || used != heap.used || allocations != heap.allocation_count return false;
    if in_range != heap.fresh_blocks - heap.spare_count return false;

    // Every free block is in the list its size says, and nothing else is.
    listed: s64;

    for bin: 0..BINS - 1 {
        row := bin / SECOND_LEVELS;
        column := bin % SECOND_LEVELS;
        head := heap.free_heads[bin];
        bit_set := ((heap.second_level[row] >> cast(u16) column) & 1) != 0;

        if (head != NONE) != bit_set return false;

        before := NONE;
        node := head;

        while node != NONE {
            block := heap.blocks[node];
            first_level, second_level := size_class(block.size);

            if block.state != FREE || block.previous_free != before || first_level * SECOND_LEVELS + second_level != bin return false;

            listed += 1;
            before = node;
            node = block.next_free;

            if listed > heap.fresh_blocks return false;
        }
    }

    if listed != free_blocks return false;

    for row: 0..FIRST_LEVELS - 1 {
        if (((heap.first_level >> cast(u64) row) & 1) != 0) != (heap.second_level[row] != 0) return false;
    }

    return true;
}

#scope_file

#import "Basic";
#import "Bit_Operations";

NONE :: -1;
UNUSED :: 0;
FREE :: 1;
USED :: 2;

SECOND_LEVEL_LOG2 :: 4;
SECOND_LEVELS :: 1 << SECOND_LEVEL_LOG2;
FIRST_LEVELS :: 64;
BINS :: FIRST_LEVELS * SECOND_LEVELS;
MAX_SIZE :: 1 << 60;
MAX_BLOCKS :: 1 << 30;

align_up :: (value: s64, alignment: s64) -> s64 {
    return (value + alignment - 1) & ~(alignment - 1);
}

// Starts with one free block covering the range. Blocks count their uses from `floor`.
setup :: (heap: *Offset_Allocator, size: s64, memory: *void, block_capacity: s64, floor: u64 = 0) {
    owned := heap.owned_memory;
    backing := heap.backing;

    heap.* = .{ size = size, blocks = cast(*Offset_Block) memory, block_capacity = block_capacity, generation_floor = floor, owned_memory = owned, backing = backing };

    for 0..BINS - 1 heap.free_heads[it] = NONE;

    whole := take_block(heap);
    block := *heap.blocks[whole];

    block.offset = 0;
    block.size = size;
    insert_free(heap, whole);
}

available_blocks :: (heap: *Offset_Allocator) -> s64 {
    return heap.block_capacity - heap.fresh_blocks + heap.spare_count;
}

// A block with nothing in it but its state, from the spare list or never used.
take_block :: (heap: *Offset_Allocator) -> s32 {
    index: s32;

    if heap.spare_head != NONE {
        index = heap.spare_head;
        heap.spare_head = heap.blocks[index].next_free;
        heap.spare_count -= 1;
    } else {
        assert(heap.fresh_blocks < heap.block_capacity, "offset allocator checks for a block before taking one");
        index = cast(s32) heap.fresh_blocks;
        heap.fresh_blocks += 1;
        heap.blocks[index].generation = heap.generation_floor;
    }

    block := *heap.blocks[index];
    generation := block.generation;

    block.* = .{ previous = NONE, next = NONE, previous_free = NONE, next_free = NONE, generation = generation, state = FREE };

    return index;
}

give_back_block :: (heap: *Offset_Allocator, index: s32) {
    block := *heap.blocks[index];

    block.state = UNUSED;
    block.next_free = heap.spare_head;
    heap.spare_head = index;
    heap.spare_count += 1;
}

// The first and second level of a block of this size: sizes under 16 each have a class, and larger ones are split into 16
// classes per power of two.
size_class :: (size: s64) -> s64, s64 {
    if size < SECOND_LEVELS return 0, size;

    top := bit_scan_reverse(cast(u64) size) - 1;
    second := (size >> cast(u64) (top - SECOND_LEVEL_LOG2)) & (SECOND_LEVELS - 1);

    return top - SECOND_LEVEL_LOG2 + 1, second;
}

// The class to search for a request of at least `size`: rounded up so every block listed there is big enough.
size_class_to_search :: (size: s64) -> s64, s64 {
    if size < SECOND_LEVELS return size_class(size);

    top := bit_scan_reverse(cast(u64) size) - 1;
    return size_class(size + (cast(s64) 1 << cast(u64) (top - SECOND_LEVEL_LOG2)) - 1);
}

insert_free :: (heap: *Offset_Allocator, index: s32) {
    block := *heap.blocks[index];
    first, second := size_class(block.size);
    bin := first * SECOND_LEVELS + second;

    block.state = FREE;
    block.previous_free = NONE;
    block.next_free = heap.free_heads[bin];

    if block.next_free != NONE heap.blocks[block.next_free].previous_free = index;

    heap.free_heads[bin] = index;
    heap.second_level[first] |= cast(u16) (cast(u64) 1 << cast(u64) second);
    heap.first_level |= cast(u64) 1 << cast(u64) first;
}

remove_free :: (heap: *Offset_Allocator, index: s32) {
    block := *heap.blocks[index];
    first, second := size_class(block.size);
    bin := first * SECOND_LEVELS + second;

    if block.previous_free != NONE heap.blocks[block.previous_free].next_free = block.next_free;
    else heap.free_heads[bin] = block.next_free;

    if block.next_free != NONE heap.blocks[block.next_free].previous_free = block.previous_free;

    block.previous_free = NONE;
    block.next_free = NONE;

    if heap.free_heads[bin] == NONE {
        heap.second_level[first] &= ~cast(u16) (cast(u64) 1 << cast(u64) second);
        if heap.second_level[first] == 0 heap.first_level &= ~(cast(u64) 1 << cast(u64) first);
    }
}

fits :: (block: *Offset_Block, size: s64, alignment: s64) -> bool {
    start := align_up(block.offset, alignment);
    return start + size <= block.offset + block.size;
}

// A free block that holds an aligned `size`, or NONE. The first block of the request's own class is tried (it may be big
// enough), then the smallest class that is certain to hold the request with any padding.
find_block :: (heap: *Offset_Allocator, size: s64, alignment: s64) -> s32 {
    first, second := size_class(size);
    own := heap.free_heads[first * SECOND_LEVELS + second];

    if own != NONE && fits(*heap.blocks[own], size, alignment) return own;

    padded := size + min(alignment - 1, heap.size);

    first, second = size_class_to_search(padded);
    if first >= FIRST_LEVELS return NONE;

    // A cast takes the shift after its operand, so the parentheses keep `~cast(u32) 0` whole.
    row := cast(u32) heap.second_level[first] & ((~cast(u32) 0) << cast(u32) second);

    if row != 0 {
        column := bit_scan_forward(row) - 1;
        return pick(heap, first, column, size, alignment);
    }

    rows := heap.first_level & ((~cast(u64) 0) << cast(u64) (first + 1));
    if first + 1 >= FIRST_LEVELS rows = 0;
    if rows == 0 return NONE;

    first = bit_scan_forward(rows) - 1;
    column := bit_scan_forward(cast(u32) heap.second_level[first]) - 1;

    return pick(heap, first, column, size, alignment);
}

// The head of a class's list, if the request fits it once aligned.
pick :: (heap: *Offset_Allocator, first: s64, second: s64, size: s64, alignment: s64) -> s32 {
    block := heap.free_heads[first * SECOND_LEVELS + second];

    if block != NONE && fits(*heap.blocks[block], size, alignment) return block;
    return NONE;
}

// Makes `before` a free block of `length` bytes covering the start of `index`, and `index` the rest.
split_before :: (heap: *Offset_Allocator, before: s32, index: s32, length: s64) {
    block := *heap.blocks[index];
    lead := *heap.blocks[before];

    lead.offset = block.offset;
    lead.size = length;
    lead.previous = block.previous;
    lead.next = index;

    if block.previous != NONE heap.blocks[block.previous].next = before;

    block.previous = before;
    block.offset += length;
    block.size -= length;
}

// Makes `after` a free block of `length` bytes covering the end of `index`, which keeps `size` bytes at its start.
split_after :: (heap: *Offset_Allocator, after: s32, index: s32, size: s64, length: s64) {
    block := *heap.blocks[index];
    rest := *heap.blocks[after];

    rest.offset = block.offset + size;
    rest.size = length;
    rest.previous = index;
    rest.next = block.next;

    if block.next != NONE heap.blocks[block.next].previous = after;

    block.next = after;
    block.size = size;
}

// Folds the block `second`, which follows `first`, into it. Neither is in a free list.
merge :: (heap: *Offset_Allocator, first: s32, second: s32) {
    block := *heap.blocks[first];
    gone := heap.blocks[second];

    block.size += gone.size;
    block.next = gone.next;

    if gone.next != NONE heap.blocks[gone.next].previous = first;

    give_back_block(heap, second);
}
