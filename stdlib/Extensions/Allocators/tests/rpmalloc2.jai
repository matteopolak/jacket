// test: only(.LINUX,.MACOS,.WINDOWS)
// rpmalloc 2.0 as `context.allocator` and its private heaps: sizes, alignment, threads and release.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Allocators";
Rp2_Thread :: #import "Thread";

HUGE :: 3 * 1024 * 1024; // Above 2 MiB a block is mapped on its own.

fill :: (block: *void, size: s64, tag: u8) {
    memset(block, tag, size);
}

holds :: (block: *void, size: s64, tag: u8) -> bool {
    bytes := cast(*u8) block;

    for 0..size - 1 if bytes[it] != tag return false;
    return true;
}

rpmalloc2_allocates_resizes_and_frees :: () {
    context.allocator = rpmalloc2_allocator;
    numbers := NewArray(1000, s64);
    for *numbers it.* = it_index * 3;

    grown := cast(*s64) realloc(numbers.data, 8000 * 8, 1000 * 8);

    require_not_null(grown);
    for 0..999 expect_equal(grown[it], it * 3);

    shrunk := cast(*s64) realloc(grown, 10 * 8, 8000 * 8);

    require_not_null(shrunk);
    for 0..9 expect_equal(shrunk[it], it * 3);

    free(shrunk);

    // A resize of nothing allocates.
    block := rpmalloc2_proc(.RESIZE, 100, 0, null, null);

    require_not_null(block);
    expect(rpmalloc2_usable_size(block) >= 100);
    free(block);
} @test

blocks_are_aligned :: () {
    context.allocator = rpmalloc2_allocator;

    heap: Rpmalloc2_Heap;

    require(init(*heap));
    defer free(*heap);

    for size: s64.[1, 8, 24, 100, 5000, 100_000, 500_000, HUGE] {
        block := alloc(size);

        expect_equal((cast(u64) block) % 16, 0);
        free(block);
    }

    alignment: s64 = 1;

    while alignment < 256 * 1024 {
        for size: s64.[1, 100, 70_000, HUGE] {
            for private: bool.[false, true] {
                block := rpmalloc2_allocate_aligned(size, alignment, ifx private then *heap else null);

                require_not_null(block);
                expect_equal((cast(u64) block) % cast(u64) alignment, 0);
                expect(rpmalloc2_usable_size(block) >= size);
                fill(block, size, 0x5a);
                expect(holds(block, size, 0x5a));

                grown := realloc(block, size * 2, size);

                require_not_null(grown);
                expect(holds(grown, size, 0x5a), "a resize keeps the bytes of an aligned block");
                free(grown);
            }
        }

        alignment *= 2;
    }
} @test

zero_sizes :: () {
    context.allocator = rpmalloc2_allocator;

    heap: Rpmalloc2_Heap;

    require(init(*heap));
    defer free(*heap);

    for allocator: Allocator.[rpmalloc2_allocator, as_allocator(*heap)] {
        first := alloc(0,, allocator);
        second := alloc(0,, allocator);

        expect_not_null(first);
        expect(first != second, "two empty blocks are different blocks");

        resized := realloc(first, 0, 0,, allocator);

        expect_not_null(resized);
        free(resized);
        free(second);
        free(cast(*void) null,, allocator);
    }
} @test

impossible_sizes_return_null :: () {
    heap: Rpmalloc2_Heap;

    require(init(*heap));
    defer free(*heap);

    for data: (*void).[null, *heap] {
        expect_null(rpmalloc2_proc(.ALLOCATE, -1, 0, null, data));
        expect_null(rpmalloc2_proc(.ALLOCATE, 1 << 62, 0, null, data));

        block := rpmalloc2_proc(.ALLOCATE, 64, 0, null, data);

        fill(block, 64, 7);

        expect_null(rpmalloc2_proc(.RESIZE, -1, 64, block, data));
        expect_null(rpmalloc2_proc(.RESIZE, 1 << 62, 64, block, data));
        expect(holds(block, 64, 7), "a failed resize leaves the block");
        rpmalloc2_proc(.FREE, 0, 0, block, data);
    }

    expect_null(rpmalloc2_allocate_aligned(-1, 64));
} @test

large_blocks :: () {
    context.allocator = rpmalloc2_allocator;
    before := rpmalloc2_statistics().huge;
    size: s64 = 40 * 1024 * 1024;
    block := alloc(size);

    require_not_null(block);
    expect(rpmalloc2_statistics().huge >= before + size);
    fill(block, size, 3);

    // Down out of the huge sizes and back up again.
    small := realloc(block, 1000, size);

    require_not_null(small);
    expect(holds(small, 1000, 3));

    large := realloc(small, HUGE, 1000);

    require_not_null(large);
    expect(holds(large, 1000, 3));
    free(large);
    expect_equal(rpmalloc2_statistics().huge, before);
} @test

rpmalloc2_caps_report :: () {
    caps := cast(Allocator_Caps) cast(u64) rpmalloc2_proc(.CAPS, 0, 0, null, null);

    expect(caps & .MULTIPLE_THREADS != 0);
    expect(caps & .FREE != 0);
    expect(caps & .CREATE_HEAP == 0, "heaps are `Rpmalloc2_Heap` values");
} @test

Worker :: struct {
    seed: s64;
    failed: bool;
}

worker_proc :: (thread: *Rp2_Thread.Thread) -> s64 {
    worker := cast(*Worker) thread.data;
    blocks: [64] *u8;
    sizes: [64] s64;
    state := cast(u64) worker.seed;

    for round: 0..3999 {
        state = state * 6364136223846793005 + 1442695040888963407;
        slot := cast(s64) ((state >> 32) % 64);
        size := cast(s64) ((state >> 16) % 3000) + 1;

        if round % 997 == 0 size = HUGE;

        tag := cast(u8) (worker.seed + slot);

        if blocks[slot] && !holds(blocks[slot], sizes[slot], tag) worker.failed = true;

        rpmalloc2_proc(.FREE, 0, 0, blocks[slot], null);
        blocks[slot] = rpmalloc2_proc(.ALLOCATE, size, 0, null, null);
        sizes[slot] = size;
        fill(blocks[slot], size, tag);
    }

    for blocks rpmalloc2_proc(.FREE, 0, 0, it, null);

    return 0;
}

many_threads :: () {
    // The calling thread's own heap is in use before and after.
    free(alloc(1,, rpmalloc2_allocator),, rpmalloc2_allocator);
    heaps := rpmalloc2_statistics().heaps;

    // A second batch after the first: its threads take over the heaps the first ones handed back.
    for batch: 0..1 {
        threads: [8] Rp2_Thread.Thread;
        workers: [8] Worker;

        for *threads {
            workers[it_index].seed = batch * 100 + it_index + 1;
            it.data = *workers[it_index];
            require(Rp2_Thread.thread_init(it, worker_proc));
            Rp2_Thread.thread_start(it);
        }

        for *threads {
            require(Rp2_Thread.thread_is_done(it, -1));
            Rp2_Thread.thread_deinit(it);
        }

        for workers expect(!it.failed, "blocks keep their contents");

        expect_equal(rpmalloc2_statistics().heaps, heaps, "an exited thread's heap is handed back");
    }
} @test

Handed_Over :: struct {
    blocks: [600] *u8;
    sizes: [600] s64;
    corrupted: bool;
}

// Frees every third block and grows the one after it, from a thread that did not allocate them.
free_on_other_thread :: (thread: *Rp2_Thread.Thread) -> s64 {
    shared := cast(*Handed_Over) thread.data;

    for index: 0..shared.blocks.count - 1 {
        block := shared.blocks[index];
        size := shared.sizes[index];
        tag := cast,trunc(u8) index;

        if index % 3 == 0 {
            if !holds(block, size, tag) shared.corrupted = true;
            rpmalloc2_proc(.FREE, 0, 0, block, null);
            shared.blocks[index] = null;
        } else if index % 3 == 1 {
            grown := rpmalloc2_proc(.RESIZE, size * 2, size, block, null);

            if !holds(grown, size, tag) shared.corrupted = true;

            fill(grown, size * 2, tag);
            shared.blocks[index] = grown;
            shared.sizes[index] = size * 2;
        }
    }

    return 0;
}

hand_over :: (shared: *Handed_Over, allocator: Allocator) {
    for *shared.blocks {
        size := ifx it_index % 50 == 0 then HUGE else 16 + it_index % 700;
        it.* = alloc(size,, allocator);
        shared.sizes[it_index] = size;
        fill(it.*, size, cast,trunc(u8) it_index);
    }

    thread: Rp2_Thread.Thread;
    thread.data = shared;
    require(Rp2_Thread.thread_init(*thread, free_on_other_thread));
    Rp2_Thread.thread_start(*thread);

    // The owner keeps allocating while the other thread frees.
    for 0..1999 free(alloc(48,, allocator),, allocator);

    require(Rp2_Thread.thread_is_done(*thread, -1));
    Rp2_Thread.thread_deinit(*thread);
}

frees_from_another_thread :: () {
    shared: Handed_Over;

    hand_over(*shared, rpmalloc2_allocator);
    expect(!shared.corrupted);

    for shared.blocks free(it,, rpmalloc2_allocator);
} @test

heap_blocks_freed_on_another_thread :: () {
    huge_before := rpmalloc2_statistics().huge;
    heap: Rpmalloc2_Heap;

    require(init(*heap));

    for round: 0..2 {
        shared: Handed_Over;

        hand_over(*shared, as_allocator(*heap));
        expect(!shared.corrupted);

        // What the other thread freed comes back to the owner, and what is left is intact.
        for 0..999 {
            block := alloc(16 + it % 700,, as_allocator(*heap));
            fill(block, 16 + it % 700, 0xee);
        }

        for shared.blocks {
            if !it continue;

            expect(holds(it, shared.sizes[it_index], cast,trunc(u8) it_index));

            // The other thread grew these with `rpmalloc2_allocator`, which moved them out of the private heap.
            if it_index % 3 == 1 free(it,, rpmalloc2_allocator);
        }
    }

    free(*heap);
    expect_equal(rpmalloc2_statistics().huge, huge_before, "every huge block is released once");
} @test

heap_releases_everything :: () {
    // A huge block of no private heap, which releasing one leaves counted.
    outside := alloc(HUGE,, rpmalloc2_allocator);

    defer free(outside,, rpmalloc2_allocator);

    huge_before := rpmalloc2_statistics().huge;
    heap: Rpmalloc2_Heap;

    require(init(*heap));

    allocator := as_allocator(*heap);

    for 0..999 alloc(16 + it,, allocator);

    first := alloc(HUGE,, allocator);
    middle := alloc(HUGE,, allocator);
    last := alloc(HUGE,, allocator);

    // A huge block freed or resized on its own leaves the heap's release with nothing stale to walk.
    free(middle,, allocator);
    last = realloc(last, 2 * HUGE, HUGE,, allocator);
    first = realloc(first, 100, HUGE,, allocator);
    free(first,, rpmalloc2_allocator);
    expect(rpmalloc2_statistics().huge >= huge_before + 2 * HUGE);

    free(*heap);
    expect_null(heap.handle);
    expect_equal(rpmalloc2_statistics().huge, huge_before);

    // Nothing the library kept from the released blocks is unmapped: new huge blocks are usable.
    again: [4] *void;

    for *again {
        it.* = alloc(HUGE,, rpmalloc2_allocator);
        fill(it.*, HUGE, cast(u8) it_index);
    }

    for again {
        expect(holds(it, HUGE, cast(u8) it_index));
        free(it,, rpmalloc2_allocator);
    }

    free(*heap); // Already released: nothing happens.
    require(init(*heap), "and can be set up again");
    expect_not_null(alloc(64,, as_allocator(*heap)));
    free(*heap);
} @test

released_heaps_are_reused :: () {
    cycle :: () {
        heap: Rpmalloc2_Heap;

        require(init(*heap));
        alloc(64,, as_allocator(*heap));
        alloc(HUGE,, as_allocator(*heap));
        free(*heap);
    }

    for 0..3 cycle();

    mapped := rpmalloc2_statistics().mapped;
    heaps := rpmalloc2_statistics().heaps;

    for 0..499 cycle();

    expect_equal(rpmalloc2_statistics().heaps, heaps);
    // It may shrink: the library drops huge mappings it had cached from earlier work in this process.
    expect(rpmalloc2_statistics().mapped <= mapped, "a released heap serves the next one");
} @test

run_on_thread :: (data: *void, procedure: Rp2_Thread.Thread_Proc) {
    thread: Rp2_Thread.Thread;
    thread.data = data;
    require(Rp2_Thread.thread_init(*thread, procedure));
    Rp2_Thread.thread_start(*thread);
    require(Rp2_Thread.thread_is_done(*thread, -1));
    Rp2_Thread.thread_deinit(*thread);
}

allocate_once :: (thread: *Rp2_Thread.Thread) -> s64 {
    free(alloc(64,, rpmalloc2_allocator),, rpmalloc2_allocator);
    return 0;
}

// Under `jacket test` this runs in its own process, so the first worker is what sets the library up.
a_thread_that_allocates_first_hands_its_heap_back :: () {
    run_on_thread(null, allocate_once);

    heaps := rpmalloc2_statistics().heaps;
    mapped := rpmalloc2_statistics().mapped;

    for 0..19 run_on_thread(null, allocate_once);

    expect_equal(rpmalloc2_statistics().heaps, heaps, "an exited thread's heap is handed back");
    expect(rpmalloc2_statistics().mapped <= mapped, "and the next thread takes it over");
} @test

// Blocks, and possibly a private heap, left behind by a thread that exits.
Left_Behind :: struct {
    heap: Rpmalloc2_Heap;
    private: bool;
    blocks: [600] *u8;
    sizes: [600] s64;
    corrupted: bool;
}

leave_blocks_behind :: (thread: *Rp2_Thread.Thread) -> s64 {
    left := cast(*Left_Behind) thread.data;
    allocator := rpmalloc2_allocator;

    if left.private {
        if !init(*left.heap) return 1;
        allocator = as_allocator(*left.heap);
    }

    for *left.blocks {
        size := ifx it_index % 100 == 0 then HUGE else 16 + it_index % 700;
        it.* = alloc(size,, allocator);
        left.sizes[it_index] = size;
        fill(it.*, size, cast,trunc(u8) it_index);
    }

    return 0;
}

// Takes what an exited thread left, without allocating first: a new thread may have the exited one's id.
release_left_behind :: (thread: *Rp2_Thread.Thread) -> s64 {
    left := cast(*Left_Behind) thread.data;

    for left.blocks {
        if !holds(it, left.sizes[it_index], cast,trunc(u8) it_index) left.corrupted = true;

        if it_index % 2 == 0 {
            rpmalloc2_proc(.FREE, 0, 0, it, null);
        } else {
            grown := rpmalloc2_proc(.RESIZE, left.sizes[it_index] * 2, left.sizes[it_index], it, null);

            if !holds(grown, left.sizes[it_index], cast,trunc(u8) it_index) left.corrupted = true;
            rpmalloc2_proc(.FREE, 0, 0, grown, null);
        }
    }

    return 0;
}

// Allocates while `release_left_behind` runs, taking over whatever heap the exited thread handed back.
churn :: (thread: *Rp2_Thread.Thread) -> s64 {
    failed := cast(*bool) thread.data;

    for round: 0..3999 {
        size := 16 + round % 700;
        block := alloc(size,, rpmalloc2_allocator);

        fill(block, size, 0x3c);

        if !holds(block, size, 0x3c) failed.* = true;

        free(block,, rpmalloc2_allocator);
    }

    return 0;
}

release_while_others_allocate :: (left: *Left_Behind) {
    failed := false;
    releaser, allocating: Rp2_Thread.Thread;
    releaser.data = left;
    allocating.data = *failed;

    require(Rp2_Thread.thread_init(*releaser, release_left_behind));
    require(Rp2_Thread.thread_init(*allocating, churn));
    Rp2_Thread.thread_start(*releaser);
    Rp2_Thread.thread_start(*allocating);

    require(Rp2_Thread.thread_is_done(*releaser, -1));
    require(Rp2_Thread.thread_is_done(*allocating, -1));
    Rp2_Thread.thread_deinit(*releaser);
    Rp2_Thread.thread_deinit(*allocating);

    expect(!left.corrupted && !failed, "blocks keep their contents");
}

blocks_outlive_their_thread :: () {
    free(alloc(1,, rpmalloc2_allocator),, rpmalloc2_allocator);
    heaps := rpmalloc2_statistics().heaps;

    for round: 0..19 {
        left: Left_Behind;

        run_on_thread(*left, leave_blocks_behind);
        release_while_others_allocate(*left);
    }

    expect_equal(rpmalloc2_statistics().heaps, heaps);
} @test

heap_outlives_its_thread :: () {
    free(alloc(1,, rpmalloc2_allocator),, rpmalloc2_allocator);
    heaps := rpmalloc2_statistics().heaps;
    huge := rpmalloc2_statistics().huge;

    for round: 0..19 {
        left: Left_Behind;
        left.private = true;

        run_on_thread(*left, leave_blocks_behind);
        require_not_null(left.heap.handle);

        // Half are freed and resized on other threads; the rest go with the heap, freed by this thread.
        if round % 2 == 0 release_while_others_allocate(*left);

        free(*left.heap);
    }

    expect_equal(rpmalloc2_statistics().heaps, heaps);
    expect_equal(rpmalloc2_statistics().huge, huge);

    // With one thread at a time, each takes over the heaps the one before it left.
    mapped: s64;

    for round: 0..19 {
        left: Left_Behind;
        left.private = true;

        run_on_thread(*left, leave_blocks_behind);
        free(*left.heap);

        if round == 0 mapped = rpmalloc2_statistics().mapped;
    }

    expect(rpmalloc2_statistics().mapped <= mapped, "the next thread's heap reuses the released one");
} @test
