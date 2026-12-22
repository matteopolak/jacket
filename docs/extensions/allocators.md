# Allocators

`#import "Extensions/Allocators"` has these allocators:

- `Frame_Arena` and `Double_Frame_Arena`: fixed-capacity bump allocators for per-frame data.
- `Stack_Allocator`: last in, first out, with `mark` and `rewind`.
- `Tlsf`: a constant-time two-level segregated fit allocator over pools you give it.
- `Object_Pool(T)`: a fixed number of same-size slots with constant-time allocate and free, for entities, particles and audio voices.
- `Handle_Pool(T)`: a pool that hands out `Handle(T)`s instead of pointers, so a stale handle is detected rather than dangling.
- `Offset_Allocator`: carves a range, such as a GPU buffer, into aligned sub-ranges and returns offsets.
- `mimalloc_allocator` and `make_heap`: the mimalloc C library as an `Allocator`, on macOS and Linux.
- `rpmalloc2_allocator` and `Rpmalloc2_Heap`: the rpmalloc 2.0 C library as an `Allocator`, on Linux, macOS and Windows.

The first six take memory you size yourself. Each of them is set up with `init` (memory from a backing allocator, default `context.allocator`) or `init_in_memory` (memory you own), handed to `context.allocator` with `as_allocator` (not the handle pool or the offset allocator, which hand out handles and offsets), and given back with `free`. `statistics` reports use. The module depends on `Basic`; the benchmarks run with `jacket bench --path stdlib/Extensions/Allocators`.

## Frame arenas

```jai
#import "Extensions/Allocators";

frames: Double_Frame_Arena;
assert(init(*frames, 1 << 20));
defer free(*frames);

context.allocator = as_allocator(*frames);
while running {
    next_frame(*frames);            // empties the arena from two frames ago
    build_scene();                  // allocates freely
    diff(previous(*frames));        // last frame's data is still valid here
}
```

- `allocate` aligns the cursor (16 bytes by default, or any power of two) and advances it. A full arena returns null and never grows.
- `reset` rewinds the cursor and counts a frame. With `poison_on_reset`, the used bytes become `0xcc`, which makes a stale pointer obvious.
- `resize` grows the latest allocation in place. Any other block is copied to the end, and its old space stays used until `reset`.
- Freeing a block does nothing.
- `Double_Frame_Arena.next_frame` makes the other arena current and resets it. Its allocator always allocates from the current arena, and resizing a block from the previous frame copies it into the current one.
- `statistics` reports `high_water`, the most the arena has held, so you can size the capacity.
- Arenas are not thread safe. Give each thread its own.

`Pool` and `Flat_Pool` are also bump allocators, but they grow (or assert when their address range runs out) and have no frame lifetime. The arenas have a hard capacity and a high-water mark and return null when full.

## Stack allocator

```jai
#import "Extensions/Allocators";

stack: Stack_Allocator;
assert(init(*stack, 64 * 1024));
defer free(*stack);

scope := mark(*stack);
scratch := allocate(*stack, 1000);
rewind(*stack, scope);
```

- `allocate` aligns the payload (16 by default) and advances the cursor. A full stack returns null.
- `free(stack, block)` of the newest block moves the cursor back, then keeps popping blocks that were freed earlier out of order.
- `free` of any other block only marks it dead. Its space comes back when the blocks above it pop, or when a `rewind` or `reset` covers it. It returns whether the cursor moved.
- Through `context.allocator`, generic code can free in any order without crashing, but only last-in, first-out frees give memory back immediately.
- `resize` of the newest block is in place. An older block moves to the top, and its old space follows the rule above.
- `mark` records the cursor. `rewind(mark)` frees everything after it, freed or not. Rewind in reverse order of marking.
- `statistics` reports use (headers and padding included), the high-water mark and live blocks.
- The allocator is not thread safe. Give each thread its own stack.

## Tlsf

A two-level segregated fit allocator in pure Jai. It allocates and frees in constant time over memory you give it, with a 16-byte header per block. Use it when allocation time must not vary, or to carve a fixed region (a static buffer, a file mapping) into freeable blocks. Allocation time is steady rather than lowest; the benchmark compares it with the default allocator.

```jai
#import "Extensions/Allocators";

tlsf: Tlsf;
assert(init(*tlsf, 1024 * 1024));          // or init_in_memory(*tlsf, memory, bytes)
defer free(*tlsf);

context.allocator = as_allocator(*tlsf);
numbers := NewArray(100, int);
array_free(numbers);
```

`init(tlsf, bytes, thread_safe, backing)` takes the pool from `backing`. `add_pool` gives a `Tlsf` up to 8 pools. The code depends on `Basic`, `Atomics` and `Bit_Operations`.

- Allocation failure returns null. Exhaustion never asserts.
- A request rounds up to the next size class before the search, so near exhaustion it can fail while a free block up to 1/16 larger than it exists (never below 256 bytes).
- `resize` grows into a free next block and shrinks by returning the tail. Otherwise it allocates, copies and frees. On failure, the old block stays valid.
- `allocate_aligned` over-allocates, splits the leading gap off as a free block, and trims the tail. Free any block, aligned or not, with `free(tlsf, block)`.
- `check` validates every block and table entry. It is meant for tests. `statistics` walks the pools.

A `Tlsf` has no lock by default. Created with `thread_safe = true`, `tlsf_proc` (and so `context.allocator`) takes a spin lock for each call and reports `MULTIPLE_THREADS`. `allocate`, `free` and `resize` never lock: call them from one thread or hold your own lock. A preempted lock holder stalls the others.

How it works:

- Free blocks are filed by size in a table of 32 first-level rows with 16 second-level slots each. The rows are powers of two from 256. Sizes under 256 bytes have an exact slot.
- Two bitmaps find the first non-empty slot at or above a request with two bit scans.
- Every block is `[previous, size|free, payload...]`. `previous` and the size give both physical neighbours, so `free` merges with free neighbours at once.
- A used block of size zero ends each pool, so no bounds checks are needed.

The allocator is the two-level segregated fit design of Masmano, Ripoll, Crespo and Real ("TLSF: a New Dynamic Memory Allocator for Real-Time Systems", 2004). See [Third-party material](../third-party.md) for every credit in the repository.

## Object pool

```jai
#import "Extensions/Allocators";

Particle :: struct { x, y: float32; life := 1.0; }

particles: Object_Pool(Particle);
assert(init(*particles, 10000));
defer free(*particles);

spark := allocate(*particles);      // set to the defaults; null when all 10000 slots are in use
free(*particles, spark);            // the slot is the next one handed out
```

- The capacity is fixed at `init`. The pool never grows, so an object keeps its address until it is freed, memory use is known up front, and a full pool returns null like the arenas do. `statistics(pool).high_water` shows how many objects were live at once, to size the capacity.
- `allocate` and `free(pool, object)` pop and push a free list and take constant time. Slots are never split or merged, so nothing fragments. `init` does not touch slots that were never used, so setting up a large pool costs the same as a small one.
- A slot is `size_of(T)` rounded up to a multiple of 8 and at least 8 bytes, and the first slot is 16-byte aligned. A type needing a stricter alignment than 16 is not supported.
- A bitmap after the last slot records which are live. `free` of a pointer that is not a live slot (freed already, from another place, or in the middle of a slot) returns false and changes nothing. `owns` tells whether a pointer is a live slot.
- `allocate` sets the object to `T`'s defaults. `reset` frees every object at once.
- `as_allocator` serves one size class to `context.allocator`: a request of up to a slot's size gets a slot, a larger one gets null. Freeing through it works in any order. Resizing inside the slot keeps the block.
- `init_in_memory` returns how many objects fit in the memory you gave, which includes the bitmap.
- The pool is not thread safe.

## Handle pool

```jai
#import "Extensions/Allocators";

Enemy :: struct { name: string; health: s32; }

enemies: Handle_Pool(Enemy);
assert(init(*enemies, 256));
defer free(*enemies);

boss, enemy := add(*enemies, .{ "boss", 500 });   // a handle to keep, and a pointer to fill in
release(*enemies, boss);
assert(get(*enemies, boss) == null);              // the handle is stale, not dangling

for *items(*enemies) it.health += 1;              // only live items, next to each other
```

- A `Handle(T)` is an index and a generation. `get` returns the item, or null for a handle that is null, was released, or belongs to another pool. A zeroed handle is never valid, and `add` returns one when the pool is full (`is_null` tests for it).
- The capacity is fixed at `init`. `add` does not move items. The items are kept in one dense array, so a loop over `items(pool)` visits only live items in memory order, and `handle_at(pool, position)` gives the handle of each.
- `release` moves the last item into the freed position, so it costs one copy and keeps the array dense. Handles still find their items, but pointers from `add` or `get` can point at a different item afterwards: keep handles, and use pointers within a frame. To release during a loop over `items`, go from the end.
- Each slot counts how many items it has held. A slot that would pass `generation_limit` generations (more than two billion by default) is retired and never reused, so a stale handle can not become valid when a count wraps. Retired slots are counted in `statistics(pool).retired` and lower the pool's usable capacity. Lowering `generation_limit` before `init` makes slots retire sooner, which the tests use.
- `reset` releases every item and makes all earlier handles stale.
- The pool is not thread safe.

## Offset allocator

```jai
#import "Extensions/Allocators";

vertices: Offset_Allocator;
assert(init(*vertices, 16 * 1024 * 1024));          // a 16 MiB buffer on the GPU
defer free(*vertices);

mesh, ok := allocate(*vertices, 4096, 256);         // the offset is a multiple of 256
assert(ok);
// write the mesh into the buffer at mesh.offset
free(*vertices, mesh);
```

- It manages a range of numbers, not memory: the range is never read or written, so it can be a vertex, uniform or staging buffer that the CPU can not address, on WebGPU, Metal or D3D12. `allocate` returns an `Offset_Range` with the offset (a multiple of the alignment you ask for, 1 by default) and the size, and `false` when nothing fits.
- Bookkeeping is a table of blocks outside the range, one per allocated or free stretch. It has `max_blocks` entries (4096 by default); an allocation can need up to two blocks, so size it for twice the live allocations you expect. When the table is full, `allocate` fails. `init_in_memory(heap, size, memory, bytes)` takes the table from memory you own.
- It is a two-level segregated fit over offsets, as `Tlsf` is over bytes: free blocks are filed by size in 64 x 16 classes with two bitmaps, so `allocate` and `free` take constant time. The first block of a request's own class is tried first, which makes asking for the whole of an empty range work. Otherwise the search starts at the class above, whose blocks all fit. Near exhaustion a request can fail when the only free block that fits is less than a 16th larger than it (plus the alignment).
- An aligned request leaves the bytes before the offset free, and any bytes after it. `free` merges a range with its free neighbours at once.
- `free(heap, range)` checks the range against its block's use count, so a range freed twice, from another allocator, or from before a `reset`, returns false and changes nothing.
- `statistics` reports used and free bytes, the largest free block and the table's use; it walks the free blocks. `check` validates all bookkeeping, for tests. Sizes up to 2^60 are supported.
- It is not thread safe.

## mimalloc

Binds [mimalloc](https://github.com/microsoft/mimalloc) (v2.2.4, MIT) as an `Allocator` for `context.allocator`. It works on macOS and Linux only; on other targets the names are not there.

```jai
#import "Extensions/Allocators";

context.allocator = mimalloc_allocator;
numbers := NewArray(1000, int);
array_free(numbers);

heap := make_heap();          // a private heap
text := copy_string("scratch",, heap);
free(heap);                   // frees `text` and everything else in it
```

- `mimalloc_proc` forwards allocate, resize and free to `mi_malloc`, `mi_realloc` and `mi_free`. Blocks are 16-byte aligned; `allocate_aligned(size, alignment)` takes any power of two.
- `mimalloc_allocator` uses the calling thread's heap and is safe from every thread. A block can be freed on a different thread from the one that allocated it.
- `make_heap` returns an `Allocator` whose data is a `mi_heap_t`. Allocate from it on the thread that made it. `free(heap)` frees every block in one call.
- `IS_THIS_YOURS` answers by address range (`mi_is_in_heap_region`). It is true for any block mimalloc handed out, not only this heap's.
- `usable_size(block)` is at least the size requested. `collect()` returns unused pages to the OS now.
- `STARTUP`, `SHUTDOWN` and `THREAD_START` do nothing. `THREAD_STOP` calls `mi_thread_done`.

mimalloc is not faster than the default allocator for single-threaded small blocks; its advantages are private heaps and cross-thread frees.

mimalloc reads `MIMALLOC_*` environment variables at startup, for example `MIMALLOC_VERBOSE=1`. The library is built into `target/native-libs/<os>-<arch>/`, where `jaic` finds it, from `tools/bindings/sources.json`; release archives ship it.

## rpmalloc 2.0

Binds [rpmalloc](https://github.com/mjansson/rpmalloc) 2.0.1 (public domain or MIT) as an `Allocator`. It works on Linux, macOS and Windows (MSVC), on x64 and ARM64; on other targets the names are not there. 2.0 is a rewrite of the allocator, so its names all carry the `2`: the `rpmalloc` module, and `Default_Allocator` with it, stay on a patched 1.4. A program can use both, and links 2.0 only if it uses one of these names.

```jai,only(linux, macos, windows)
#import "Extensions/Allocators";

context.allocator = rpmalloc2_allocator;
numbers := NewArray(1000, int);
array_free(numbers);

level: Rpmalloc2_Heap;        // a private heap
assert(init(*level));
text := copy_string("scratch",, as_allocator(*level));
free(*level);                 // frees `text` and everything else in it
```

### When to choose it

- `Default_Allocator` is what `context.allocator` starts as. It works on every target and refuses pointers it did not hand out. Keep it unless a measurement of your program says otherwise.
- rpmalloc 2.0 and mimalloc are both general allocators with private heaps and cross-thread frees. Which is faster depends on the program, so measure both.
- Only rpmalloc 2.0 works on Windows here, and it counts heaps and mapped bytes.
- mimalloc has `collect` and `MIMALLOC_*` settings. Choose it when address space is limited (`ulimit -v`, a container that caps virtual memory): rpmalloc 2.0 reserves 256 MiB at a time, though it commits only what it uses.

### Use

- `rpmalloc2_allocator` is safe from every thread, and any thread can free or resize any block.
- Threads need no setup or teardown. A thread's heap is made at its first allocation and handed back when the thread exits.
- Blocks outlive the thread that made them: free or resize them later from any thread. An `Rpmalloc2_Heap` does too, and once its thread has exited any thread may `free(*heap)`.
- `init(*heap)` gives an `Rpmalloc2_Heap` to the calling thread. Only that thread allocates from `as_allocator(*heap)`; any other use of it asserts. `free(*heap)` releases all its blocks at once, so no other thread may still be using them.
- Another thread frees or resizes a private heap's blocks through `rpmalloc2_allocator`. A block that such a resize has to move leaves the heap and must be freed on its own.
- Blocks are 16-byte aligned. `rpmalloc2_allocate_aligned(size, alignment, heap)` takes a power of two below 256 KiB; a resize keeps only 16.
- A negative size, or one the system can not provide, returns null and leaves the old block as it was.
- `rpmalloc2_usable_size(block)` is at least the size requested.
- `rpmalloc2_statistics()` counts heaps in use, mapped address space and blocks over 2 MiB, for the whole process. The library's count of committed memory is wrong after a heap is released, so it is not reported.
- `free` of a pointer that did not come from rpmalloc 2.0 is undefined.

The library is built with fixes to 2.0.1, without which releasing a private heap can crash, freeing its blocks from another thread races, and exiting threads can leak their heaps. `stdlib/internal/bindings/rpmalloc2/first-class-heaps.patch` describes them.

