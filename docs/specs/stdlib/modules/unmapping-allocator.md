# Unmapping_Allocator


## Public declaration inventory

- `Unmapping_Allocator :: struct`
- `get_unmapping_allocator :: () -> Allocator`
- `deinit_unmapping_allocator :: (a: Allocator)`
- `deinit :: (ua: *Unmapping_Allocator)`
- `unmapping_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void`


## Public type

### `Unmapping_Allocator`

`Unmapping_Allocator` is the state of the allocator returned by `get_unmapping_allocator`. Callers use it through the returned allocator and release it with `deinit` or `deinit_unmapping_allocator`.

## Contracts and constraints

`get_unmapping_allocator()` creates an allocator backed by OS virtual-memory reservation and page protection. Allocation rounds the writable region to pages so that the requested range ends immediately before a protected page; zero/small Windows requests receive at least an 8-byte writable region. Allocation failure logs the OS error and returns null. Free changes the old region to read-only and keeps it mapped, so stale reads/writes fault; addresses are not recycled. Resize always allocates a new region, copies `min(old_size, requested_size)` when allocation succeeds, then protects the old region. If new allocation fails, the old region is left unprotected/live. This allocator is expensive and memory consumption grows with freed allocations. It supports thread calls through a mutex but rejects heap creation/destruction and ownership queries by assertion. `deinit_unmapping_allocator` releases the allocator's own tracking state; it does not free or protect outstanding allocations. OS page-protection support controls availability.


Platform coverage note: PS5 branches exist, but their declarations are not specified here; exports for those targets are unspecified.
