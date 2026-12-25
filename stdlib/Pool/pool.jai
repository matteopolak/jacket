// The size in bytes of the blocks a pool allocates when none is given.
// Sources: [@jblow-stream-2025-03-17-documentholio, 2:12:45]
POOL_BUCKET_SIZE_DEFAULT :: 65536;
// The size from which an allocation gets a block of its own, when none is given.
// Sources: [@jblow-stream-2025-03-17-documentholio, 2:10:58], [@jblow-stream-cutting-down-trees, 0:59:17]
POOL_OVERSIZED_SIZE_DEFAULT :: 6554;

// A bump allocator that hands out memory from large blocks and frees it all at once.
//
// Allocation is a pointer bump inside the current block (`memblock_size` bytes, 64 KiB by default); a request
// that does not fit starts a new block. A request of `oversized_size` bytes or more (about 6.5 KB by default),
// or one too large for a block, gets a block of its own. Individual allocations are never freed: freeing
// through the allocator interface does nothing, and growing one copies it to fresh memory, leaving the old
// space unused until the pool is reset. Memory is not zeroed, and each allocation is aligned to `alignment`
// (8 by default, a power of two).
//
// `reset` gives every block back to the pool for reuse and frees the oversized ones; `release` also hands the
// blocks back to the underlying allocator. A pool must be released, or it leaks; the memory debugger reports the
// blocks of a pool that never was. Blocks come from `block_allocator`, which `set_allocators` fills in (or the
// first `get`) with `context.allocator`.
// With the program parameter `USE_UNMAPPING_ALLOCATOR` it is the Unmapping_Allocator, which makes blocks read-only on
// reset and never reuses or unmaps them. A `Pool` must not be copied while it holds memory, and it is not thread safe.
//
// Set `overwrite_memory` to fill reset blocks with `0xcc`, which makes use after reset easier to spot, and
// `logging_options` to log oversized allocations.
//
// ```jai
// pool: Pool;
// defer release(*pool);
//
// numbers := cast(*int) get(*pool, 10 * size_of(int));
// for 0..9 numbers[it] = it;
// assert(numbers[9] == 9);
//
// allocator := Allocator.{ pool_allocator_proc, *pool };
// {
//     push_allocator(allocator);
//     text := copy_string("allocated from the pool"); // freed by reset, not by free
//     assert(text.count == 23);
// }
//
// reset(*pool); // everything above is gone
// ```
// Sources: [@tsoding-daily-2023-06-27-do-we-even-need-garbage-collector, 0:34:06], [@rluba/jai-postgres, module.jai:69], [@rluba/uniform, nfa.jai:11]
Pool :: struct {
    memblock_size: s64 = POOL_BUCKET_SIZE_DEFAULT;
    oversized_size: s64 = POOL_OVERSIZED_SIZE_DEFAULT;
    alignment := 16;
    current_memblock: *Memblock;
    current_pos: *u8;
    bytes_left: s64;
    block_allocator: Allocator;
    unused_memblocks: *Memblock;
    used_memblocks: *Memblock;
    first_used_memblock: *Memblock;
    out_of_band_allocations: *Memblock;
    overwrite_memory := false;
    free_memblocks_on_reset := false;
    logging_options: enum_flags u32 {
        LOG_OVERSIZED_ALLOCATIONS :: 1;
        LOG_OVERSIZED_ALLOCATIONS_AS_ERRORS :: 2;
        LOG_OVERSIZED_ALLOCATIONS_STACK_TRACE :: 4;
    }
}

// Chooses the allocator the pool takes its blocks from: `block_allocator` if given, else `context.allocator`.
//
// The first `get` calls it when nothing was chosen. Calling it again once an allocator is set logs an error and changes
// nothing. With the program parameter `USE_UNMAPPING_ALLOCATOR` the default is the unmapping allocator and
// `free_memblocks_on_reset` is turned on.
//
// ```jai
// pool: Pool;
// set_allocators(*pool);
// defer release(*pool);
// assert(get(*pool, 8) != null);
// ```
// Sources: [@jblow-2015-05-21-demo-implicit-context, 0:04:54], [@jblow-stream-cutting-down-trees, 1:15:01], [@rluba/jai-postgres, module.jai:70]
set_allocators :: (pool: *Pool, block_allocator: Allocator = .{}) {
    if pool.block_allocator.proc {
        context.logger("Pool allocator is already selected\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return;
    }

    pool.block_allocator = block_allocator;
    if !pool.block_allocator.proc {
        #if USE_UNMAPPING_ALLOCATOR {
            pool.block_allocator = U.get_unmapping_allocator();
            pool.free_memblocks_on_reset = true;
        } else pool.block_allocator = context.allocator;
    }

    assert(pool.block_allocator.proc != pool_allocator_proc || pool.block_allocator.data != pool, "a Pool cannot take its blocks from itself; call set_allocators before making it the context allocator");
}

// Returns `nbytes` bytes aligned to the pool's alignment, or `null` when the underlying allocator fails or the size is too large to represent.
//
// The memory is uninitialized and stays valid until `reset` or `release`. A size of zero is fine. A non-power-of-two
// alignment or a negative size fails an assert.
//
// ```jai
// pool: Pool;
// defer release(*pool);
// a := cast(*int) get(*pool, size_of(int));
// b := cast(*int) get(*pool, size_of(int));
// a.* = 1;
// b.* = 2;
// assert(a.* == 1 && b.* == 2);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, examples/experiment_allocation_eviction.jai:88], [@ivo-balbaert/the_way_to_jai, examples/34/34.3_pool.jai:6], [@drshapeless/json-parser, module.jai:1095]
get :: (pool: *Pool, nbytes: s64) -> *void {
    assert(nbytes >= 0 && pool.alignment > 0 && (pool.alignment & (pool.alignment - 1)) == 0);
    // Include both public linked headers and the private backing-size word.
    // An unrepresentable extent cannot be passed to a signed-size allocator.
    if nbytes > 0x7fffffffffffffff - pool.alignment - HEADER_SIZE - 8 return null;
    if !pool.block_allocator.proc set_allocators(pool);

    if nbytes >= pool.oversized_size || nbytes + pool.alignment + HEADER_SIZE > pool.memblock_size {
        block := allocate_block(pool, nbytes + pool.alignment + HEADER_SIZE);
        if !block return null;

        block.next = pool.out_of_band_allocations;
        pool.out_of_band_allocations = block;

        if pool.logging_options != 0 {
            flags := Log_Flags.NONE;
            if (pool.logging_options & .LOG_OVERSIZED_ALLOCATIONS_AS_ERRORS) != 0 flags = .ERROR;

            context.logger("Pool oversized allocation\n", context.logger_data, Log_Info.{ common_flags = flags });

            if (pool.logging_options & .LOG_OVERSIZED_ALLOCATIONS_STACK_TRACE) != 0 {
                node := context.stack_trace;
                while node {
                    if node.info write_strings("  ", node.info.name, "\n", to_standard_error = true);
                    node = node.next;
                }
            }
        }

        return cast(*void) align_forward(cast(s64) block + HEADER_SIZE, pool.alignment);
    }

    aligned := align_forward(cast(s64) pool.current_pos, pool.alignment);
    skipped := aligned - cast(s64) pool.current_pos;

    if !pool.current_memblock || skipped + nbytes > pool.bytes_left {
        block := pool.unused_memblocks;
        // Kept blocks from before `memblock_size` was raised are too small now.
        while block && block_bytes(block) < pool.memblock_size {
            pool.unused_memblocks = block.next;
            free_block(pool, block);
            block = pool.unused_memblocks;
        }

        if block pool.unused_memblocks = block.next;
        else block = allocate_block(pool, pool.memblock_size);
        if !block return null;

        block.next = pool.used_memblocks;
        pool.used_memblocks = block;
        if !pool.first_used_memblock pool.first_used_memblock = block;

        pool.current_memblock = block;
        pool.current_pos = cast(*u8) block + HEADER_SIZE;
        pool.bytes_left = block_bytes(block) - HEADER_SIZE;
        aligned = align_forward(cast(s64) pool.current_pos, pool.alignment);
        skipped = aligned - cast(s64) pool.current_pos;
    }

    result := cast(*u8) aligned;

    pool.bytes_left -= skipped + nbytes;
    pool.current_pos = result + nbytes;

    return result;
} @BorrowsElement(0,unknown,0)

// Gives all memory back to the pool: oversized blocks are freed, ordinary blocks are kept for reuse (or freed too, with
// `free_memblocks_on_reset`).
//
// Every pointer from `get` is invalid afterwards. With `overwrite_memory` the reused blocks are filled with `0xcc` first.
// Safe to call on an empty pool.
//
// ```jai
// pool: Pool;
// defer release(*pool);
// get(*pool, 100);
// reset(*pool);
// bytes, oversized := calculate_used_memory(pool);
// assert(bytes == 0 && oversized == 0);
// ```
// Sources: [@breush/lava-jai, modules/Sill/managers/message.jai:40], [@katajisto/trueno, src/world.jai:237], [@corruptmemory/jai-http, modules/http_server/server.jai:493]
reset :: (pool: *Pool) {
    Debug_Context.allocator_released_everything(Allocator.{ pool_allocator_proc, pool });
    block := pool.out_of_band_allocations;
    while block {
        next := block.next;
        free_block(pool, block);
        block = next;
    }

    pool.out_of_band_allocations = null;
    block = pool.used_memblocks;
    while block {
        next := block.next;

        if pool.overwrite_memory memset(cast(*u8) block + HEADER_SIZE, STAMP, block_bytes(block) - HEADER_SIZE);

        if pool.free_memblocks_on_reset free_block(pool, block);
        else {
            block.next = pool.unused_memblocks;
            pool.unused_memblocks = block;
        }

        block = next;
    }

    pool.used_memblocks = null;
    pool.first_used_memblock = null;
    pool.current_memblock = null;
    pool.current_pos = null;
    pool.bytes_left = 0;
} @ResetsElements

// Resets the pool and frees all its blocks through `block_allocator`. The pool can be used again; it takes new blocks on the next `get`.
//
// ```jai
// pool: Pool;
// get(*pool, 100);
// release(*pool);
// ```
// Sources: [@rluba/jai-postgres, module.jai:71], [@rluba/uniform, nfa.jai:12], [@jai-toolbox/assets, module.jai:266]
release :: (pool: *Pool) {
    reset(pool);
    block := pool.unused_memblocks;
    while block {
        next := block.next;
        free_block(pool, block);
        block = next;
    }

    pool.unused_memblocks = null;
} @ResetsElements

// How much the pool has handed out: the bytes used in ordinary blocks (including their headers and alignment padding) and the number of oversized blocks.
//
// ```jai
// pool: Pool;
// defer release(*pool);
// get(*pool, 100);
// bytes, oversized := calculate_used_memory(pool);
// assert(bytes >= 100 && oversized == 0);
// get(*pool, 100000);
// bytes, oversized = calculate_used_memory(pool);
// assert(oversized == 1);
// ```
// Sources: [@rluba/tidy, example/example.jai:101]
calculate_used_memory :: (pool: Pool) -> inband_size: s64, outband_count: s64 {
    block := pool.used_memblocks;
    bytes: s64;

    while block {
        bytes += block_bytes(block);
        block = block.next;
    }

    block = pool.out_of_band_allocations;
    count: s64;

    while block {
        count += 1;
        block = block.next;
    }

    return bytes - pool.bytes_left, count;
}

// The `Allocator_Proc` for a pool: use it as `Allocator.{ pool_allocator_proc, *pool }`.
//
// Allocate and resize take memory from the pool (a resize copies, and never reuses the old space); free does nothing;
// shutdown calls `release`. `IS_THIS_YOURS` is answered for addresses inside any block the pool has handed out, ordinary
// or oversized. Unsupported modes fail an assert.
//
// ```jai
// pool: Pool;
// set_allocators(*pool); // blocks come from the allocator in effect now
// defer release(*pool);
//
// push_allocator(Allocator.{ pool_allocator_proc, *pool });
// text := copy_string("in the pool");
// assert(text == "in the pool");
// ```
// Sources: [@rluba/jai-postgres, module.jai:73], [@rluba/uniform, compile.jai:151], [@ivo-balbaert/the_way_to_jai, examples/34/34.3_pool.jai:8]
pool_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "Pool";
        }

        return cast(*void) cast(u64) (Allocator_Caps.IS_THIS_YOURS | .HINT_I_AM_A_FAST_BUMP_ALLOCATOR);
    }

    pool := cast(*Pool) allocator_data;

    assert(pool != null);
    if mode == .ALLOCATE return get(pool, requested_size);

    if mode == .RESIZE {
        result := get(pool, requested_size);
        if result && old_memory memcpy(result, old_memory, min(old_size, requested_size));
        return result;
    }

    if mode == .FREE return null;

    if mode == .STARTUP {
        if !pool.block_allocator.proc set_allocators(pool);
        return null;
    }

    if mode == .SHUTDOWN {
        release(pool);
        return null;
    }

    if mode == .IS_THIS_YOURS {
        block := pool.used_memblocks;
        while block {
            address := cast(u64) old_memory;
            if address >= cast(u64) block + HEADER_SIZE && address < cast(u64) block + cast(u64) block_bytes(block) return cast(*void) 1;
            block = block.next;
        }

        block = pool.out_of_band_allocations;
        while block {
            address := cast(u64) old_memory;
            if address >= cast(u64) block + HEADER_SIZE && address < cast(u64) block + cast(u64) block_bytes(block) return cast(*void) 1;
            block = block.next;
        }

        return null;
    }

    assert(false, "unsupported Pool allocator mode");

    return null;
}

#scope_file
STAMP :: 0xcc;
HEADER_SIZE :: size_of(Memblock);

#import "Basic";
Debug_Context :: #import "internal/basic-context";
#if USE_UNMAPPING_ALLOCATOR U :: #import "Unmapping_Allocator";

Memblock :: struct {
    next: *Memblock;
    data: void;
}

allocate_block :: (pool: *Pool, bytes: s64) -> *Memblock {
    if bytes < 0 || bytes > 0x7fffffffffffffff - 8 return null;

    raw := pool.block_allocator.proc(.ALLOCATE, bytes + 8, 0, null, pool.block_allocator.data);
    if !raw return null;

    (cast(*s64) raw).* = bytes + 8;
    Debug_Context.allocator_acquired(pool.block_allocator, raw, bytes + 8);

    return cast(*Memblock) (cast(*u8) raw + 8);
}

// The size a block was allocated with, its header included. The word before it records that plus its own 8 bytes.
block_bytes :: (block: *Memblock) -> s64 {
    return (cast(*s64) (cast(*u8) block - 8)).* - 8;
}

free_block :: (pool: *Pool, block: *Memblock) {
    raw := cast(*u8) block - 8;
    size := (cast(*s64) raw).*;
    Debug_Context.allocator_released(pool.block_allocator, raw);
    pool.block_allocator.proc(.FREE, 0, size, raw, pool.block_allocator.data);
}
