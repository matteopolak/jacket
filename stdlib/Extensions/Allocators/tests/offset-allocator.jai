// The offset allocator: exact fits, alignment, exhaustion, merging, stale ranges, a full table of blocks, reset, and
// that it never touches the range it manages.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Allocators";

allocates_the_whole_range :: () {
    heap: Offset_Allocator;

    require(init(*heap, 1000));
    defer free(*heap);

    whole, ok := allocate(*heap, 1000);

    expect(ok, "an empty range hands out all of itself");
    expect_equal(whole.offset, 0);
    expect_equal(whole.size, 1000);

    _, more := allocate(*heap, 1);

    expect(!more, "nothing left");
    expect(free(*heap, whole));
    expect(check(*heap));

    stats := statistics(*heap);

    expect_equal(stats.free_blocks, 1);
    expect_equal(stats.largest_free, 1000);
    expect_equal(stats.high_water, 1000);
} @test

rejects_unusable_requests :: () {
    heap: Offset_Allocator;

    require(init(*heap, 100));
    defer free(*heap);

    expect(!succeeds(*heap, 0), "zero bytes");
    expect(!succeeds(*heap, -4), "negative bytes");
    expect(!succeeds(*heap, 101), "bigger than the range");
    expect_equal(statistics(*heap).allocations, 0);
    expect(succeeds(*heap, 100, 64), "an alignment past the size is fine at offset 0");

    nothing: Offset_Allocator;

    expect(!succeeds(*nothing, 8), "an allocator that was never set up");
    expect(!init(*nothing, 0));
    expect(!init(*nothing, -1));
    expect(!init(*nothing, 1 << 61));
    expect(!init(*nothing, 100, 0));
} @test

succeeds :: (heap: *Offset_Allocator, size: s64, alignment := 1) -> bool {
    _, ok := allocate(heap, size, alignment);
    return ok;
}

offsets_are_aligned :: () {
    heap: Offset_Allocator;

    require(init(*heap, 1 << 20));
    defer free(*heap);

    ranges: [..] Offset_Range;

    defer array_free(ranges);

    alignments := s64.[1, 2, 4, 16, 256, 4096, 65536, 1, 256];

    for alignment: alignments {
        range, ok := allocate(*heap, 100 + alignment_index(alignments, alignment), alignment);

        require(ok, tprint("alignment % size %", alignment, 100 + alignment_index(alignments, alignment)));
        expect_equal(range.offset % alignment, 0, tprint("aligned to %", alignment));
        array_add(*ranges, range);
        expect(check(*heap));
    }

    // No two overlap.
    for a: 0..ranges.count - 1 {
        for b: a + 1..ranges.count - 1 {
            first := ranges[a];
            second := ranges[b];
            expect(first.offset + first.size <= second.offset || second.offset + second.size <= first.offset, "no overlap");
        }
    }

    for ranges expect(free(*heap, it));

    expect(check(*heap));
    expect_equal(statistics(*heap).free_blocks, 1);
} @test

alignment_index :: (values: [] s64, value: s64) -> s64 {
    for values if it == value return it_index;
    return 0;
}

alignment_padding_becomes_free_space :: () {
    heap: Offset_Allocator;

    require(init(*heap, 1024));
    defer free(*heap);

    first, _ := allocate(*heap, 10); // 0..10
    second, ok := allocate(*heap, 100, 256);

    require(ok);
    expect_equal(first.offset, 0);
    expect_equal(second.offset, 256);

    // The 246 bytes in front of it are free and can be used.
    gap, gap_ok := allocate(*heap, 246);

    expect(gap_ok);
    expect_equal(gap.offset, 10);
    expect(check(*heap));
} @test

free_merges_neighbours_in_any_order :: () {
    heap: Offset_Allocator;

    require(init(*heap, 900));
    defer free(*heap);

    a, _ := allocate(*heap, 300);
    b, _ := allocate(*heap, 300);
    c, _ := allocate(*heap, 300);

    expect_equal(statistics(*heap).free_blocks, 0);
    expect(free(*heap, b));
    expect_equal(statistics(*heap).free_blocks, 1);
    expect(free(*heap, c));
    expect_equal(statistics(*heap).free_blocks, 1, "c merges into b");
    expect(free(*heap, a));
    expect_equal(statistics(*heap).free_blocks, 1, "a merges the two");
    expect_equal(statistics(*heap).largest_free, 900);
    expect(check(*heap));

    whole, ok := allocate(*heap, 900);

    expect(ok && whole.offset == 0, "the range is whole again");
} @test

stale_and_foreign_ranges_are_rejected :: () {
    heap: Offset_Allocator;
    other: Offset_Allocator;

    require(init(*heap, 1000));
    require(init(*other, 1000));
    defer free(*heap);
    defer free(*other);

    first, _ := allocate(*heap, 100);

    expect(free(*heap, first));
    expect(!free(*heap, first), "freed twice");

    second, _ := allocate(*heap, 100);

    expect_equal(second.offset, first.offset);
    expect(!free(*heap, first), "the old range does not free its successor");
    expect_equal(statistics(*heap).allocations, 1);
    expect(!free(*heap, .{}), "a range that was never allocated");
    expect(!free(*other, second), "another allocator's range");
    expect(!free(*heap, .{ offset = second.offset, size = second.size, block = second.block, generation = second.generation + 1 }));
    expect(free(*heap, second));

    failed, ok := allocate(*heap, 5000);

    expect(!ok && !free(*heap, failed), "the range of a failed allocation");
} @test

a_full_table_of_blocks_fails_cleanly :: () {
    table: [4] Offset_Block;
    heap: Offset_Allocator;

    require(init_in_memory(*heap, 1000, table.data, table.count * size_of(Offset_Block)));

    a, _ := allocate(*heap, 100); // one block, with the rest free: two
    b, _ := allocate(*heap, 100); // three
    c, _ := allocate(*heap, 100); // four
    _, ok := allocate(*heap, 100);

    expect(!ok, "a fifth block would be needed for the rest");
    expect(check(*heap));
    expect_equal(statistics(*heap).blocks_used, 4);

    expect(free(*heap, b));
    _, ok = allocate(*heap, 100);
    expect(ok, "freeing makes room in the table");
    expect(free(*heap, a) && free(*heap, c));
    expect(check(*heap));
} @test

reset_frees_everything_and_keeps_old_ranges_stale :: () {
    heap: Offset_Allocator;

    require(init(*heap, 1000));
    defer free(*heap);

    old: [..] Offset_Range;

    defer array_free(old);

    for 1..5 {
        range, _ := allocate(*heap, 100);
        array_add(*old, range);
    }

    reset(*heap);

    stats := statistics(*heap);

    expect_equal(stats.used, 0);
    expect_equal(stats.free_blocks, 1);
    expect_equal(stats.allocations, 0);
    expect(check(*heap));

    for 1..5 {
        _, ok := allocate(*heap, 100);
        require(ok);

        for old expect(!free(*heap, it), "a range from before the reset");
    }

    expect_equal(statistics(*heap).allocations, 5);
} @test

never_touches_the_managed_range :: () {
    // The range is described by numbers only: the allocator works for sizes no memory could back.
    heap: Offset_Allocator;

    require(init(*heap, 1 << 40, 64));
    defer free(*heap);

    a, _ := allocate(*heap, 1 << 38, 1 << 30);
    b, _ := allocate(*heap, 1 << 38, 1 << 30);

    expect_equal(a.offset, 0);
    expect(b.offset >= a.size && b.offset % (1 << 30) == 0);
    expect(free(*heap, a) && free(*heap, b));
    expect(check(*heap));
    expect_equal(statistics(*heap).largest_free, 1 << 40);
} @test

small_sizes_have_exact_classes :: () {
    heap: Offset_Allocator;

    require(init(*heap, 64));
    defer free(*heap);

    ranges: [..] Offset_Range;

    defer array_free(ranges);

    for 1..16 {
        range, ok := allocate(*heap, 4);
        require(ok, tprint("slot %", it));
        array_add(*ranges, range);
    }

    expect(!succeeds(*heap, 1), "full");
    for ranges expect(free(*heap, it));

    expect(check(*heap));
    expect(succeeds(*heap, 64));
} @test

init_in_memory_limits :: () {
    table: [8] Offset_Block;
    heap: Offset_Allocator;

    expect(!init_in_memory(*heap, 100, table.data, 0), "no memory for a block");
    expect(!init_in_memory(*heap, 100, table.data, size_of(Offset_Block) - 1));
    expect(!init_in_memory(*heap, 0, table.data, table.count * size_of(Offset_Block)));
    expect(!init_in_memory(*heap, 100, null, 1000));
    expect(init_in_memory(*heap, 100, table.data, size_of(Offset_Block)), "one block is enough for an unsplit range");
    expect(succeeds(*heap, 100));
    expect(!succeeds(*heap, 1));
} @test
