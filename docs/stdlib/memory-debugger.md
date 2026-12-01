# Memory debugger

Basic's memory debugger records live allocations for leak reports and memory visualization. It also runs during compile-time execution when the program enables `MEMORY_DEBUGGER`.

## Enabling it

`MEMORY_DEBUGGER` and `VISUALIZE_MEMORY_DEBUGGER` are Basic import parameters. This enables tracking without the viewer:

```jai
#import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);
```

With visualization on, the debugger tries to connect to a separate viewer. `Unable to connect to memory visualization channel` means that connection failed. Tracking still works.

`create_heap` needs no `start_debugger` call, because recording the heap starts the debugger. `Preamble` treats `Pool` and `Flat_Pool` allocators like any other, since the debugger sees them. Only temporary storage is skipped.

## What is tracked

The allocation wrappers tell the debugger when an allocator hands out or releases storage. Records are indexed by address, with a separate index for heap handles. Allocator capabilities decide whether an individual free releases a tracked allocation.

- Zero-byte ranges are not recorded. A bump allocator can return one address for several empty ranges and for the next nonempty one, which would look like a duplicate live allocation.
- Heap handles stay tracked even though their records have size zero.
- A debugger starts with the first call through `allocator_call`, and only hears of what happens after that.

### Allocators that free everything at once

An allocator that ignores `.FREE` and gives everything back at once (`Pool`, `Flat_Pool`) reports that with `release_all_allocations(Allocator.{ proc, data })` from its reset and fini. Every live range the allocator owns stops being live, and ranges handed out afterwards are tracked as new.

- The call costs the number of ranges that allocator owns. The debugger keeps a list per owner, keyed by the allocator's data pointer, and `destroy_heap` uses the same lists.
- The allocator must have instance data.
- It reaches the debugger through hooks registered in `internal/basic-context`. It works whichever import parameters the allocator's own module used, and does nothing when no debugger is tracking.
- Every debugger that starts registers its own `Debug_Hooks` there, and each notification goes to all of them. Debuggers made by different `internal/basic` parameters keep separate records and all hear about a reset.

### Blocks

The blocks a `Pool` takes from its block allocator are reported as blocks (`allocator_acquired` and `allocator_released`). A pool that is never released shows in leak reports as its blocks.

Code that holds the debugger's lock and uses a `Pool` must set `context.inside_memory_debugger`, as the leak report builder does. Otherwise the block would try to take the lock again.

A `Flat_Pool` reports its committed pages as one block, under the pool's own allocator. The block grows as `get` commits pages: the old record is released and a larger one recorded. The block goes away in `fini`. `reset` forgets the ranges and keeps the block.

Blocks have their own record kind and index, separate from ranges, because a block can start at the address of the first range inside it. Blocks are not on an owner's list, so `release_all_allocations` never clears them.

## Leak reports

The leak report counts both ranges and blocks and tells them apart by record. A pointer into a block marks the block and any range there as reachable.

A report sorts its allocations once by ordinal and once by address, in separate lists for ranges and blocks (`internal/basic/leak-reports.jai`). Each pointer found while scanning is binary-searched in both lists, so a report costs about N log N rather than N squared.

- A lookup that needs one owner takes the range over the block that contains it.
- Marking reachability marks every range and block that holds the pointer.
- Blocks can nest and overlap ranges. Each list also keeps the greatest end seen so far, and the search walks back only while an earlier item can still cover the address.

The rest of the report is linear or N log N too. Summaries are matched by a hash of their trace, ownership chains are shortened as they are walked (`chain_root`), and the final order is a stable merge sort by weight. `this_allocation_is_not_a_leak` and its siblings find their record through the address index.

## What it relies on

Basic's context and allocator interface, `Hash_Table` for address indexes, stack-trace metadata, and `Protocol_For_Memory_Visualization` for viewer messages.

## Changing it

Bookkeeping is in `stdlib/internal/basic/memory-debugger.jai`. Notifications come from `allocator-call.jai` beside it. Keep heap identity separate from allocation size.

Tests in `stdlib/Basic/tests/`:

- `zero-size-pool-debugging.jai`: empty strings, resizing an empty range and report totals with a flat-pool allocator.
- `flat-pool-debugging.jai` and `pool-debugging.jai`: reset, release and block tracking.
- `pool-debugging-instances.jai`: two debuggers side by side.

```sh
JAIC_STDLIB="$PWD/stdlib" jacket test --path stdlib/Basic --exact zero-size-pool-debugging --interp
```
