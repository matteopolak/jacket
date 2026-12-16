// Small blocks for the things a UI makes in thousands: nodes, signals, effects, scopes and the
// arrays they own. Each size class keeps a list of freed blocks, so making and disposing a row
// reuses what the last row gave back and the heap is asked for a chunk at a time, not a block.
// Every block has a 16 byte header with its class, so `FREE` needs no size.

#scope_module

POOL_GRANULE :: 16;
POOL_CLASSES :: 128; // blocks of up to 2 048 bytes; larger ones go to the backing allocator
POOL_CHUNK :: 64 * 1024;
POOL_HEADER :: 16;
POOL_LARGE :: -1;
POOL_LARGE_HEADER :: 32;

Pool_Block :: struct {
    next: *Pool_Block;
}

// Just before every block. A block that went to the backing allocator has its size in the 16 bytes
// before that.
Pool_Header :: struct {
    class: s64;
    pool: *Small_Pool;
}

Small_Pool :: struct {
    free_lists: [POOL_CLASSES] *Pool_Block;
    chunks: *Pool_Block; // every chunk, linked through its first word
    cursor: *u8;
    left: s64;
    backing: Allocator; // where chunks come from: the allocator that was current at the first one
    served: s64; // blocks handed out since the pool was made
    chunks_made: s64;
    large: s64; // blocks handed to the backing allocator
}

pool_allocator :: (pool: *Small_Pool) -> Allocator {
    return .{ pool_allocator_proc, pool };
}

pool_allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    pool := cast(*Small_Pool) data;

    if mode == .ALLOCATE return pool_take(pool, size);

    if mode == .FREE {
        pool_give(pool, old_memory);
        return null;
    }

    if mode == .RESIZE {
        if !old_memory return pool_take(pool, size);

        header := cast(*Pool_Header) (cast(*u8) old_memory - POOL_HEADER);
        capacity := ifx header.class == POOL_LARGE then (cast(*s64) header)[-2] else (header.class + 1) * POOL_GRANULE;

        if size <= capacity return old_memory;

        result := pool_take(pool, size);

        memcpy(result, old_memory, min(old_size, size));
        pool_give(pool, old_memory);

        return result;
    }

    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "UI small block pool";
        }

        return cast(*void) cast(u64) (Allocator_Caps.FREE | .HINT_I_AM_A_FAST_BUMP_ALLOCATOR);
    }

    return null;
}

pool_take :: (pool: *Small_Pool, size: s64) -> *void {
    pool.served += 1;

    class := (max(size, 1) - 1) / POOL_GRANULE;

    if class >= POOL_CLASSES {
        pool.large += 1;
        base := alloc(size + POOL_LARGE_HEADER, pool_backing(pool));
        (cast(*s64) base).* = size;
        header := cast(*Pool_Header) (cast(*u8) base + POOL_HEADER);
        header.class = POOL_LARGE;
        header.pool = pool;

        return cast(*u8) base + POOL_LARGE_HEADER;
    }

    block := pool.free_lists[class];

    if block {
        pool.free_lists[class] = block.next;
        return block;
    }

    bytes := (class + 1) * POOL_GRANULE + POOL_HEADER;

    if pool.left < bytes {
        base := alloc(POOL_CHUNK, pool_backing(pool));
        chunk := cast(*Pool_Block) base;
        chunk.next = pool.chunks;
        pool.chunks = chunk;
        pool.chunks_made += 1;
        pool.cursor = cast(*u8) base + POOL_HEADER;
        pool.left = POOL_CHUNK - POOL_HEADER;
    }

    header := cast(*Pool_Header) pool.cursor;
    header.class = class;
    header.pool = pool;
    pool.cursor += bytes;
    pool.left -= bytes;

    return cast(*u8) header + POOL_HEADER;
}

pool_give :: (pool: *Small_Pool, memory: *void) {
    if !memory return;

    header := cast(*Pool_Header) (cast(*u8) memory - POOL_HEADER);

    if header.class == POOL_LARGE {
        free(cast(*u8) memory - POOL_LARGE_HEADER, pool.backing);
        return;
    }

    block := cast(*Pool_Block) memory;
    block.next = pool.free_lists[header.class];
    pool.free_lists[header.class] = block;
}

pool_backing :: (pool: *Small_Pool) -> Allocator {
    if !pool.backing.proc pool.backing = context.allocator;
    return pool.backing;
}

// Give every chunk back. Nothing made from the pool may be used afterwards.
pool_release :: (pool: *Small_Pool) {
    chunk := pool.chunks;

    while chunk {
        next := chunk.next;
        free(chunk, pool.backing);
        chunk = next;
    }

    pool.* = .{};
}

// A zeroed `T` from the pool, which gives it back with `pool_free`.
pool_new :: (pool: *Small_Pool, $T: Type) -> *T {
    item := cast(*T) pool_take(pool, size_of(T));
    Initialize(item);
    return item;
}

// Give back a block from any pool: its header says which.
pool_free :: (item: *void) {
    if !item return;

    header := cast(*Pool_Header) (cast(*u8) item - POOL_HEADER);
    pool_give(header.pool, item);
}
