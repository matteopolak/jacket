# Allocators

`Extensions/Allocators` has allocators for memory you size yourself, such as per-frame arenas and pools for game objects, and bindings to mimalloc and rpmalloc 2.0. `context.allocator` starts as `Default_Allocator`; keep it unless a measurement of your program says otherwise.

| You want | Use |
| --- | --- |
| data that lives for one frame or one pass of a loop | `Frame_Arena`, `Double_Frame_Arena` |
| temporary data freed in reverse order | `Stack_Allocator` |
| freeable blocks of any size from a fixed region, in constant time | `Tlsf` |
| a fixed number of objects of one type that keep their addresses | `Object_Pool(T)` |
| objects referred to by handles, stored next to each other | `Handle_Pool(T)` |
| sub-ranges of a GPU buffer or other memory the CPU can't address | `Offset_Allocator` |
| another general-purpose allocator | `mimalloc_allocator`, `rpmalloc2_allocator` |

The allocators you size share one shape. `init` takes memory from a backing allocator (`context.allocator` by default) and `init_in_memory` uses memory you own. `statistics` reports use, `free` gives back what `init` took, and the ones that hand out memory become an `Allocator` through `as_allocator`. Their capacity is fixed, so a full one returns null rather than growing. None of them locks, except a `Tlsf` you make thread safe, so give each thread its own.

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

A `Frame_Arena` hands out a fixed block by moving a cursor. `allocate` aligns to 16 bytes, or to any power of two you ask for, freeing a single block does nothing and `reset` frees them all. Resizing the latest allocation grows it in place, while resizing any other copies it to the end and leaves the old space in use until `reset`.

A `Double_Frame_Arena` keeps the previous frame's data valid for the whole current one. `next_frame` switches to the other arena and resets it, and `previous` reaches last frame's. Resizing a block from the previous frame copies it into the current one.

Set `poison_on_reset` to fill used bytes with `0xcc`, which makes a stale pointer obvious. A `Frame_Arena`'s `statistics` include `high_water`, the most it has held, which helps you size it. `Pool` and `Flat_Pool` are also bump allocators, but they grow and have no notion of a frame.

## Stack allocator

`mark` records the cursor and `rewind(mark)` frees everything allocated since, so rewind in the reverse order of marking.

You can also free single blocks in any order, which is what lets generic code use it through `context.allocator`, but memory comes back only from the top. Freeing the newest block moves the cursor back, past any blocks below it that were already freed. Freeing an older block marks it dead until the ones above it go. `free` returns whether the cursor moved. Resizing the newest block happens in place, and resizing an older one moves it to the top.

## Tlsf

`Tlsf` is a two-level segregated fit allocator, for when allocation time must not vary, or a fixed region such as a static buffer or a file mapping has to hand out blocks you can free. `allocate` and `free` take constant time, and each block has a 16-byte header. The time is steady rather than the lowest possible.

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

`init(tlsf, bytes, thread_safe, backing)` takes its pool from `backing`, and `add_pool` adds more, up to 8 in all. A full allocator returns null. Because a request is rounded up to a size class before the search, it can fail near exhaustion while a free block up to a sixteenth larger (at least 256 bytes) still exists. `resize` grows into a free neighbour or gives back the tail where it can, and otherwise allocates, copies and frees, leaving the old block valid if that fails. Use `allocate_aligned` for stricter alignments; `free` releases those blocks too.

With `thread_safe`, calls through `context.allocator` take a spin lock. Direct calls to `allocate`, `free` and `resize` never do. `check` validates every block, for tests. The design is Masmano, Ripoll, Crespo and Real's ("TLSF: a New Dynamic Memory Allocator for Real-Time Systems", 2004); see [Third-party material](../third-party.md).

## Object pool

`Object_Pool(T)` is a fixed number of slots on a free list, for things like particles or audio voices. `allocate` returns an object set to `T`'s defaults, or null when every slot is taken, and `free(pool, object)` makes that slot the next one handed out. An object keeps its address while it lives. Unused slots aren't touched by `init`, so a large pool sets up as quickly as a small one.

A slot is `size_of(T)` rounded up to 8 bytes, the first is 16-byte aligned, and stricter alignments aren't supported. Freeing something that isn't a live object, including freeing twice, returns false and changes nothing, and `owns` asks in advance. `as_allocator` serves this one size to `context.allocator`, returning null for larger requests. `reset` frees everything.

## Handle pool

`Handle_Pool(T)` keeps its items in one dense array and refers to them by `Handle(T)`, an index and a generation, so a stale handle is rejected instead of pointing at freed memory. `add` returns a handle and a pointer, or a null handle when the pool is full, and `get` returns null for a null or released handle. A zeroed handle is never valid. Use a handle only with the pool that made it, since another pool can't tell it apart from its own.

A loop over `items(pool)` visits the live items in memory order, and `handle_at(pool, position)` gives the handle of each. `release` moves the last item into the gap, so a pointer from `add` or `get` can then point at a different item. Keep handles, use pointers only within a frame, and iterate from the end if you release inside the loop. A slot that reaches `generation_limit` generations (over two billion by default) is retired, so a handle can never become valid again, and `reset` makes every handle stale.

## Offset allocator

`Offset_Allocator` divides a range of numbers and never touches the memory they stand for, so it can carve up a vertex, uniform or staging buffer. `allocate` returns an `Offset_Range`, with an offset that is a multiple of the alignment you ask for (1 by default), or false. `free(heap, range)` returns false for a range already freed or from before a `reset`. As with handles, a range belongs to the allocator that made it.

Its bookkeeping is a separate table of `max_blocks` entries (4096 by default), one per allocated or free stretch. An allocation can need two, so size it for twice the live allocations you expect. It supports sizes up to 2^60. Near exhaustion, a request can fail when the only block that fits is less than a sixteenth larger than it (plus the alignment), though asking for the whole of an empty range always works.

## mimalloc

[mimalloc](https://github.com/microsoft/mimalloc) 2.2.4 (MIT) is available as an `Allocator` on macOS and Linux. Release archives ship the library.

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

`mimalloc_allocator` is safe to use from every thread, and a block may be freed on a different one. Blocks are 16-byte aligned and `allocate_aligned(size, alignment)` takes any power of two. Only the thread that made a `make_heap` heap allocates from it. `collect` returns unused pages to the system, a thread that is finishing can pass `THREAD_STOP`, and `MIMALLOC_*` environment variables such as `MIMALLOC_VERBOSE=1` are read at startup.

## rpmalloc 2.0

[rpmalloc](https://github.com/mjansson/rpmalloc) 2.0.1 (public domain or MIT) is available on Linux, macOS and Windows (MSVC), on x64 and ARM64. It is separate from the `rpmalloc` module, which binds the older 1.4 that `Default_Allocator` uses. All its names carry a `2`, so a program can use both.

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

Any thread may allocate, free or resize through `rpmalloc2_allocator` without setting anything up. Allocating through an `Rpmalloc2_Heap` is only for the thread that `init`ed it. `free(*heap)` releases all its blocks, so no other thread may still be using them, and once the owning thread has exited any thread may call it. Blocks are 16-byte aligned, and `rpmalloc2_allocate_aligned` takes a power of two under 256 KiB, though resizing keeps only 16. `free` of a pointer it didn't give out is undefined. `rpmalloc2_statistics()` counts heaps in use, mapped address space and large blocks for the whole process.

## mimalloc or rpmalloc 2.0

Both are general allocators with private heaps that accept frees from any thread, and which is faster depends on your program, so measure. Only rpmalloc 2.0 runs on Windows here. Choose mimalloc when address space is limited, for example under `ulimit -v` or in a container that caps virtual memory, because rpmalloc 2.0 reserves 256 MiB at a time even though it commits only what it uses.
