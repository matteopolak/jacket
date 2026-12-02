# Pool


## Public declaration inventory

- `POOL_BUCKET_SIZE_DEFAULT :: 65536`
- `POOL_OVERSIZED_SIZE_DEFAULT :: 6554`
- `Pool :: struct`
- `set_allocators :: (pool: *Pool, block_allocator : Allocator = .{})`
- `get :: (using pool: *Pool, nbytes: s64) -> *void`
- `release :: (using pool: *Pool)`
- `reset :: (using pool: *Pool)`
- `pool_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void`
- `calculate_used_memory :: (using pool: Pool) -> inband_size: s64, outband_count: s64`



## Public aggregate shapes and enum values

### `Pool`

```jai
Pool :: struct {

    memblock_size:   s64 = POOL_BUCKET_SIZE_DEFAULT;
    oversized_size:  s64 = POOL_OVERSIZED_SIZE_DEFAULT;
    alignment := 8;

    block_allocator  : Allocator;

    overwrite_memory        := false;

    free_memblocks_on_reset := false;

    logging_options: enum_flags u32 {
        LOG_OVERSIZED_ALLOCATIONS             :: 0x1;
        LOG_OVERSIZED_ALLOCATIONS_AS_ERRORS   :: 0x2;
        LOG_OVERSIZED_ALLOCATIONS_STACK_TRACE :: 0x4;
    }
}
```

Callers must not read or modify the omitted bookkeeping fields.
## Behavioral contract

`Pool` is a bulk-lifetime allocator. `get(nbytes)` returns uninitialized storage aligned to `alignment` (default 8), advancing within a block; negative sizes are invalid. If `nbytes >= oversized_size`, it obtains a separately tracked out-of-band allocation from `block_allocator`. If the backing allocator fails, `get` returns null. `pool_allocator_proc` answers `IS_THIS_YOURS` for addresses inside any block it handed out, ordinary or oversized. Ordinary block exhaustion requests another block; failure to obtain one also returns null. Configure the backing allocator before allocations that depend on it. `pool_allocator_proc` selects the default allocator on its first allocation when `block_allocator.proc` is null.

`reset` invalidates all returned storage, frees all out-of-band allocations, and either retains ordinary blocks for reuse or frees them when `free_memblocks_on_reset` is true. With `overwrite_memory`, used blocks are stamped to help expose stale references. `release` performs reset and then frees retained blocks as well. `pool_allocator_proc` treats individual FREE as a no-op; RESIZE allocates fresh pool storage and copies the common prefix, so the old allocation remains part of the pool until bulk cleanup. It rejects thread start/stop and heap create/destroy operations by assertion, and ownership query only recognizes addresses within tracked used blocks. `calculate_used_memory` reports in-band bytes accounted from used blocks minus remaining bytes in the current block, plus the count of outstanding out-of-band blocks; it is accounting, not a per-allocation size query.

The default block and oversized thresholds are 65,536 and 6,554 bytes; alignment defaults to 8 and must be a power of two (it is not validated). Optional overwrite-on-reset stamps used blocks to help expose stale pointers. The module parameter `USE_UNMAPPING_ALLOCATOR` defaults false. When true, and no explicit allocator is passed to `set_allocators`, the pool selects the Unmapping_Allocator and sets `free_memblocks_on_reset` true. An explicitly supplied allocator still takes precedence and does not have that flag changed by this option. Consequently reset frees both ordinary and oversized backing allocations through the selected allocator; release additionally frees any retained ordinary blocks. The pool does not itself own or destroy the selected allocator. Any retention or page-protection behavior after a backing `FREE` is that allocator's contract (the Unmapping_Allocator retains freed mappings as inaccessible memory). With the option false and no explicit allocator, the active context allocator is captured.

`set_allocators` takes effect only while the pool has no backing allocator selected. It checks whether `pool.block_allocator.proc` is non-null; if it is, the call logs an error and leaves the existing selection unchanged. A default-initialized pool can be configured. The selection is made by an earlier `set_allocators` call, or by the first block allocation through `get` or the allocator procedure when no allocator was chosen. `reset` and `release` keep `block_allocator` and `free_memblocks_on_reset`, so `set_allocators` remains rejected after either. The module defines no separate `fini` operation. Copying a `Pool` value is not prevented by this check. For safe use, select one backing allocator before allocations and keep its lifetime valid for every retained pool block.

When oversized-allocation logging is enabled, the messages are written through Basic logging and can include stack traces.

## Portability notes

A `Pool` that declares no module parameters rejects `#import "Pool"(USE_UNMAPPING_ALLOCATOR = true)` with `Too many module parameters`.