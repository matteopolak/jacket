# Allocators

`Extensions/Allocators` has allocators for memory you size yourself (per-frame arenas, a stack, a constant-time general allocator, pools for game objects and one for ranges such as a GPU buffer) and bindings to mimalloc and rpmalloc 2.0. Keep `Default_Allocator`, which is what `context.allocator` starts as, unless a measurement of your program says otherwise.

The ones you size are set up with `init`, taking memory from a backing allocator (`context.allocator` by default), or `init_in_memory` for memory you own, report their use with `statistics` and give back what `init` took with `free`. Those that hand out memory go into `context.allocator` through `as_allocator`. Their capacity is fixed, so a full one returns null rather than growing, and none of them locks, apart from a `Tlsf` made thread safe, so give each thread its own.

```jai
#import "Basic";
#import "Extensions/Allocators";

Enemy :: struct { name: string; health: s32; }

main :: () {
    frames: Double_Frame_Arena;
    assert(init(*frames, 1 << 16));
    defer free(*frames);
    for frame: 0..2 {
        next_frame(*frames);        // empties the arena from two frames ago
        NewArray(100, int,, as_allocator(*frames));
    }

    stack: Stack_Allocator;
    assert(init(*stack, 4096));
    defer free(*stack);
    scope := mark(*stack);
    allocate(*stack, 1000);
    rewind(*stack, scope);
    print("stack in use: %\n", statistics(*stack).used);

    enemies: Handle_Pool(Enemy);
    assert(init(*enemies, 256));
    defer free(*enemies);
    boss, _ := add(*enemies, .{ "boss", 500 });
    add(*enemies, .{ "imp", 20 });
    release(*enemies, boss);
    print("boss: %, left: %\n", get(*enemies, boss), items(*enemies).count);

    vertices: Offset_Allocator;
    assert(init(*vertices, 1 << 20));
    defer free(*vertices);
    mesh, ok := allocate(*vertices, 4096, 256);
    print("% % %\n", ok, mesh.offset, mesh.size);
    free(*vertices, mesh);
    print("% again\n", free(*vertices, mesh));
}
```

```text
stack in use: 0
boss: null, left: 1
true 0 4096
false again
```

## Frame arenas

`Frame_Arena` and `Double_Frame_Arena` hand out a fixed block by moving a cursor, for data that lives for one iteration of a loop. `allocate` aligns the cursor (16 bytes by default, or any power of two), `reset` rewinds it and counts a frame, and freeing a block does nothing. A double arena keeps the previous frame's data valid for the whole current one: `next_frame` makes the other arena current and resets it, `previous` reaches the last frame's, and resizing a block of the previous frame copies it into the current one. `resize` grows the latest allocation in place and copies any other to the end, whose old space stays used until `reset`. With `poison_on_reset` used bytes become `0xcc`, which makes a stale pointer obvious, and a `Frame_Arena`'s `statistics` gives `high_water`, the most it ever held, for sizing. `Pool` and `Flat_Pool` are bump allocators too, but they grow, or assert when the address range runs out, and have no frame lifetime.

## Stack allocator

`allocate` moves a cursor and a full stack returns null. `free` of the newest block moves the cursor back and keeps popping blocks that were freed out of order earlier, while freeing any other block only marks it dead, its space returning when the blocks above pop or a `rewind` or `reset` covers it; `free` returns whether the cursor moved. So generic code may free in any order through `context.allocator`, but only last in, first out gives memory back at once. `resize` of the newest block is in place and of an older one moves it to the top. `mark` records the cursor and `rewind(mark)` frees everything after it, freed or not, so rewind in reverse order of marking. `statistics` includes headers and padding and counts live blocks.

## Tlsf

A two-level segregated fit allocator in Jai, for when allocation time mustn't vary or a fixed region (a static buffer, a file mapping) has to become freeable blocks. `allocate` and `free` take constant time over memory you give it, with a 16-byte header per block, and the time is steady rather than the lowest possible, which the benchmark compares with the default allocator.

```jai
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    tlsf: Tlsf;
    assert(init(*tlsf, 1024 * 1024));    // or init_in_memory(*tlsf, memory, bytes)
    defer free(*tlsf);

    context.allocator = as_allocator(*tlsf);
    numbers := NewArray(100, int);
    array_free(numbers);
    print("%\n", check(*tlsf));
}
```

```text
true
```

`init(tlsf, bytes, thread_safe, backing)` takes its pool from `backing`, and `add_pool` allows up to 8 pools. Exhaustion returns null and never asserts. A request is rounded up to the next size class before the search, so near exhaustion it can fail while a free block up to a sixteenth larger exists (never under 256 bytes). `resize` grows into a free neighbour and shrinks by returning the tail, and otherwise allocates, copies and frees, leaving the old block valid on failure. `allocate_aligned` over-allocates, splits the leading gap off as a free block and trims the tail, and every block is freed with `free(tlsf, block)`. `check` validates every block and table entry, for tests, and `statistics` walks the pools.

Without `thread_safe` there is no lock. With it, calls through `tlsf_proc` (and so `context.allocator`) take a spin lock and report `MULTIPLE_THREADS`, while direct `allocate`, `free` and `resize` never lock, and a preempted holder stalls the others. Inside, free blocks are filed by size in 32 first-level rows of 16 slots, the rows being powers of two from 256 and smaller sizes getting exact slots, two bitmaps finding a fitting slot with two bit scans. A block is `[previous, size|free, payload...]`, which gives both physical neighbours so that `free` merges at once, and a used block of size zero ends each pool, so no bounds checks are needed. The design is Masmano, Ripoll, Crespo and Real's ("TLSF: a New Dynamic Memory Allocator for Real-Time Systems", 2004); see [Third-party material](../third-party.md).

## Object pool

`Object_Pool(T)` is a fixed number of same-size slots on a free list, for entities, particles or audio voices. `allocate` sets the object to `T`'s defaults and returns null when every slot is in use, `free(pool, object)` returns the slot as the next one handed out, both in constant time, and an object keeps its address while it lives. `init` doesn't touch unused slots, so a large pool sets up as fast as a small one. A slot is `size_of(T)` rounded up to 8 bytes, the first one 16-byte aligned, and a stricter alignment isn't supported. A bitmap records the live slots, so `free` of anything else, or twice, returns false and changes nothing, and `owns` asks. `as_allocator` serves one size class to `context.allocator`, giving null for a larger request and keeping a block that's resized within its slot. `reset` frees everything at once and `init_in_memory` returns how many objects fit, bitmap included.

## Handle pool

`Handle_Pool(T)` keeps items next to each other and refers to them by `Handle(T)`, an index and a generation, so that a stale handle is rejected instead of dangling. `add` returns a handle and a pointer, or a null handle when full (`is_null`), and `get` returns null for a null or released handle. A handle belongs to the pool that made it: another pool cannot tell it apart from its own. A zeroed handle is never valid. The items are one dense array, so a loop over `items(pool)` visits only live ones in memory order, and `handle_at(pool, position)` gives the handle of each. `release` moves the last item into the freed place, which keeps the array dense and means pointers from `add` or `get` can then point at another item: keep handles and use pointers within a frame, and release from the end inside a loop over `items`. A slot that would pass `generation_limit` generations (more than two billion by default) is retired and never reused, so a count can't wrap around into validity; `statistics(pool).retired` counts them, and `reset` releases everything and makes every handle stale.

## Offset allocator

`Offset_Allocator` manages a range of numbers rather than memory, never reading or writing it, so it can carve a vertex, uniform or staging buffer the CPU can't address, on WebGPU, Metal or D3D12. `allocate` returns an `Offset_Range` with an offset that is a multiple of the alignment you ask for (1 by default) and a size, or false. The bookkeeping is a table of blocks outside the range, `max_blocks` (4096 by default) long, one per allocated or free stretch, and since an allocation can need two, size it for twice the live allocations you expect; `init_in_memory(heap, size, memory, bytes)` takes it from your memory. It's two-level segregated fit again, over offsets, in 64 × 16 classes, so both operations are constant time; the first block of a request's own class is tried first, which lets you ask for the whole of an empty range, and near exhaustion a request can fail when the only block that fits is less than a sixteenth larger (plus the alignment). `free(heap, range)` checks the range against its block's use count, so freeing twice or from before a `reset` returns false. A range belongs to the allocator that made it: another allocator cannot tell it apart from its own. `statistics` walks the free blocks, `check` validates the bookkeeping for tests, and sizes up to 2^60 are supported.

## mimalloc

[mimalloc](https://github.com/microsoft/mimalloc) 2.2.4 (MIT) as an `Allocator`, on macOS and Linux; elsewhere the names aren't there.

```jai
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    context.allocator = mimalloc_allocator;
    numbers := NewArray(1000, int);
    array_free(numbers);

    heap := make_heap();                  // a private heap
    text := copy_string("scratch",, heap);
    print("%\n", text);
    free(heap);                           // frees `text` and everything else in it
}
```

```text
scratch
```

`mimalloc_allocator` uses the calling thread's heap, is safe from every thread and lets a block be freed on another. Blocks are 16-byte aligned and `allocate_aligned(size, alignment)` takes any power of two. A `make_heap` heap is allocated from only on the thread that made it, and its `IS_THIS_YOURS` answers by address range, so it's true for any mimalloc block. `usable_size` is at least the requested size, `collect` returns unused pages to the system now, `THREAD_STOP` calls `mi_thread_done` and `MIMALLOC_*` environment variables such as `MIMALLOC_VERBOSE=1` are read at startup. The library is built into `target/native-libs/<os>-<arch>/`, where `jaic` finds it, from `tools/bindings/sources.json`, and release archives ship it.

## rpmalloc 2.0

[rpmalloc](https://github.com/mjansson/rpmalloc) 2.0.1 (public domain or MIT) as an `Allocator`, on Linux, macOS and Windows (MSVC) on x64 and ARM64. It isn't the `rpmalloc` module, which binds the older, patched 1.4 behind `Default_Allocator`; all its names carry a `2`, a program can use both and links 2.0 only when it uses one.

```jai
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    context.allocator = rpmalloc2_allocator;
    numbers := NewArray(1000, int);
    array_free(numbers);

    level: Rpmalloc2_Heap;                // a private heap
    assert(init(*level));
    text := copy_string("scratch",, as_allocator(*level));
    print("%\n", text);
    free(*level);                         // frees `text` and everything else in it
}
```

```text
scratch
```

`rpmalloc2_allocator` is safe from every thread, any thread may free or resize any block, and a thread needs no setup: its heap is made at the first allocation and handed back when it exits, its blocks living on. An `Rpmalloc2_Heap` belongs to the thread that `init`ed it, only that thread allocating through `as_allocator(*heap)` (anything else asserts), and `free(*heap)` releases every block, so no other thread may still be using them; once its thread has exited any thread may. Other threads free its blocks through `rpmalloc2_allocator`, and a block such a resize moves leaves the heap and is freed on its own. Blocks are 16-byte aligned, `rpmalloc2_allocate_aligned(size, alignment, heap)` takes a power of two under 256 KiB (a resize keeps only 16), a negative or unsatisfiable size returns null and leaves the old block, `rpmalloc2_usable_size` is at least the request and `free` of a pointer it didn't give is undefined. `rpmalloc2_statistics()` counts heaps in use, mapped address space and blocks over 2 MiB for the whole process; committed memory isn't reported because the library's count is wrong after a heap is released. The library is built with fixes without which releasing a private heap can crash, cross-thread frees race and exiting threads leak heaps (`stdlib/internal/bindings/rpmalloc2/first-class-heaps.patch`).

## Choosing between them

rpmalloc 2.0 and mimalloc are both general allocators with private heaps and cross-thread frees, and which is faster depends on the program, so measure both. Only rpmalloc 2.0 runs on Windows here, and it counts heaps and mapped bytes. mimalloc has `collect` and its settings, and is the one when address space is limited (`ulimit -v`, a container capping virtual memory), since rpmalloc 2.0 reserves 256 MiB at a time though it commits only what it uses. `jacket bench --path stdlib/Extensions/Allocators` measures the module.
