# Default_Allocator

## Public declaration inventory

The allocator interface and entry points are exported. The module parameters are `ENABLE_ASSERTS := true` and `ENABLE_VALIDATE_ARGS := true`.
X64 (except iOS) and Nintendo Switch 2:

- `allocator :: Allocator.{allocator_proc, null}`
- `allocator_default_heap: *(opaque heap handle)`
- `allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void`
- `initialize_if_needed :: inline () -> did_init: bool`
- `finalize :: ()`
- `unsafe_reset :: inline ()`
- `is_initialized :: inline () -> bool`
- `usable_size :: inline (ptr: *void) -> s64`
- `is_this_yours :: (heap: (opaque heap handle), memory: *void) -> bool`
- `heap_free_all :: (heap: (opaque heap handle))`
- `global_statistics :: () -> (process statistics aggregate)`
- `heap_statistics :: (heap: (opaque heap handle)) -> (per-heap statistics aggregate)`

Fallback targets:

- `allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void`
- `unsafe_reset :: inline ()`

## Public type members

A pointer to the opaque heap handle is the value that `allocator_default_heap`, `is_this_yours`, `heap_free_all` and `heap_statistics` accept.
## Behavioral contract and constraints

The optimized allocator branch is selected for X64 except iOS, and for Nintendo Switch 2. Other targets use the C runtime allocation fallback. The optimized branch advertises heap creation, freeing, resizing, and ownership checks through `Allocator_Caps`; the fallback does not support heap creation or ownership checks and advertises multiple-thread use, freeing, and resizing. The capability set has no separate multiple-heaps bit: `CREATE_HEAP` indicates support for creating additional heap handles. `allocator_proc` uses `allocator_data` as an optional heap handle in the optimized branch. With `ENABLE_VALIDATE_ARGS` (default true), optimized allocation and resize reject sizes at or above the largest signed 64-bit value minus one memory span. The statistics-enabled variant adds counter fields to the statistics aggregates returned by `global_statistics` and `heap_statistics` and gives the counters their values; the standard optimized branch has no live statistics counters. Non-optimized fallback targets do not expose the optimized heap/statistics API.

With argument validation enabled, optimized allocation and resize requests at or above the limit described above return null. Allocation failure otherwise returns null; no stronger failure guarantee is documented. Pointers must be released with the compatible allocator and are invalid after release. `unsafe_reset` is intended only in a child process after `fork`, to clear inherited lock state; its fallback implementation is a no-op.

Both branches start a block on a 64-byte boundary when it is 64 bytes or larger, and otherwise keep malloc's alignment, so `New` of a type declared `#align 64` (whose size is a multiple of 64) is aligned and freed like any other block. A block that is resized to 64 bytes or more is moved onto a boundary; one that shrinks keeps its place. Alignments above 64 are not provided.

In the standard optimized implementation, `global_statistics` returns the documented dummy aggregate, while `heap_statistics` reports the heap’s cached size/span byte counts. The separate statistics-enabled variant adds counter fields; counters conditioned on `ENABLE_STATISTICS` have no values when that option is disabled. The API is tied to the target operating system’s virtual-memory and C runtime facilities.


Platform coverage note: exports for PS5 and Switch 2 targets are unspecified.
