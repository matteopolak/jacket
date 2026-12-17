// Setup limits, empty and oversized requests, aligned blocks mixed with the rest, statistics
// totals, and the allocator procedure's modes.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Allocators";

setup_rejects_unusable_ranges :: () {
    storage: [4096] u8;
    tlsf: Tlsf;

    expect(!init_in_memory(*tlsf, storage.data, 0), "no bytes");
    expect(!init_in_memory(*tlsf, storage.data, -5), "negative bytes");
    expect(!init_in_memory(*tlsf, storage.data, 16), "too small for a header and a block");
    expect(!init_in_memory(*tlsf, storage.data + 1, 40), "misaligned and too small after alignment");
    expect_equal(tlsf.pool_count, 0);

    expect(init_in_memory(*tlsf, storage.data + 1, 200), "an odd start is rounded inwards");
    block := allocate(*tlsf, 8);

    require(block != null);
    expect((cast(u64) block & 15) == 0, "payload stays aligned");
    expect(check(*tlsf), "consistent");

    stack_backed: Tlsf;

    expect(!init(*stack_backed, 0), "init with zero bytes");
    expect(!init(*stack_backed, -1), "init with negative bytes");
    expect(!init(*stack_backed, 1 << 40), "init past the size limit");
} @test

pool_count_is_limited :: () {
    storage: [MAX_POOLS + 2][256] u8;
    tlsf: Tlsf;

    require(init_in_memory(*tlsf, storage[0].data, 256));

    for 1..MAX_POOLS - 1 expect(add_pool(*tlsf, storage[it].data, 256), tprint("pool %", it));

    expect(!add_pool(*tlsf, storage[MAX_POOLS].data, 256), "one pool too many");
    expect(!add_pool(*tlsf, storage[MAX_POOLS].data, 0), "empty pool");
    expect_equal(tlsf.pool_count, MAX_POOLS);
    expect(check(*tlsf), "consistent with all pools");

    stats := statistics(*tlsf);

    expect_equal(stats.free_blocks, MAX_POOLS);
    expect_equal(stats.used_blocks, 0);

    // A block never spans two pools, so a request of two pools' worth fails.
    expect(allocate(*tlsf, stats.largest_free_payload / 2) != null, "half a pool fits");
    expect(allocate(*tlsf, stats.largest_free_payload * 2) == null, "two pools do not join");
} @test

empty_and_oversized_requests :: () {
    storage: [8192] u8;
    tlsf: Tlsf;

    require(init_in_memory(*tlsf, storage.data, storage.count));

    zero := allocate(*tlsf, 0);

    expect(zero != null && allocation_size(zero) >= 0, "a zero-byte block");
    expect(allocate(*tlsf, -1) == null, "negative size");
    expect(allocate(*tlsf, 0x7fffffffffffffff) == null, "largest s64");
    expect(allocate(*tlsf, 1 << 39) == null, "past the block limit");
    expect(allocate_aligned(*tlsf, -1, 64) == null, "negative aligned size");
    expect(allocate_aligned(*tlsf, 1 << 39, 64) == null, "oversized aligned request");
    expect(allocate_aligned(*tlsf, 16, 1 << 39) == null, "oversized alignment");
    expect(resize(*tlsf, zero, -1) == null, "negative resize");
    expect(resize(*tlsf, zero, 1 << 39) == null, "oversized resize");
    expect(resize(*tlsf, null, -1) == null, "resize of nothing to a negative size");

    free(*tlsf, null);
    free(*tlsf, zero);
    expect(check(*tlsf), "consistent");
    expect_equal(statistics(*tlsf).used_blocks, 0);
} @test

block_sizes_cover_the_request :: () {
    storage: [1 << 16] u8;
    tlsf: Tlsf;

    require(init_in_memory(*tlsf, storage.data, storage.count));

    for size: s64.[0, 1, 15, 16, 17, 31, 32, 33, 255, 256, 257, 1000, 4095, 4096, 5000] {
        block := allocate(*tlsf, size);

        require(block != null, tprint("size %", size));
        expect(allocation_size(block) >= size && allocation_size(block) % 16 == 0, tprint("allocation size for %: %", size, allocation_size(block)));
        expect(owns(*tlsf, block), "owned");
        memset(block, 0x5a, size);
        free(*tlsf, block);
    }

    expect(check(*tlsf), "consistent");
    expect_equal(statistics(*tlsf).free_blocks, 1);
} @test

statistics_account_for_every_byte :: () {
    storage: [1 << 15] u8;
    tlsf: Tlsf;

    require(init_in_memory(*tlsf, storage.data, storage.count));

    blocks: [20] *void;
    for 0..19 blocks[it] = allocate(*tlsf, (it + 1) * 37);
    for 0..19 if it % 3 == 0 free(*tlsf, blocks[it]);

    stats := statistics(*tlsf);

    expect(stats.used_blocks > 0 && stats.free_blocks > 1, "mixed state");
    // The pool is the used and free blocks plus one sentinel header.
    expect_equal(stats.used_bytes + stats.free_bytes + 16, stats.pool_bytes);
    expect(stats.largest_free_payload <= stats.free_bytes, "largest free block fits in the free total");
    expect(check(*tlsf), "consistent");

    // A request that stays clear of the largest block's size class is served from it.
    big := allocate(*tlsf, stats.largest_free_payload - stats.largest_free_payload / 8 - 32);

    expect(big != null, "a request well inside the largest free block succeeds");
} @test

aligned_blocks_mix_with_ordinary_ones :: () {
    tlsf: Tlsf;

    require(init(*tlsf, 1 << 20));
    defer free(*tlsf);

    live: [48] *void;
    sizes: [48] s64;
    seed: u64 = 99;

    tlsf_edge_next :: (seed: *u64) -> u64 {
        seed.* = seed.* * 6364136223846793005 + 1442695040888963407;
        return seed.* >> 33;
    }

    alignments := s64.[1, 16, 32, 64, 256, 1024, 4096];

    for step: 0..5999 {
        slot := cast(s64) (tlsf_edge_next(*seed) % 48);
        size := cast(s64) (tlsf_edge_next(*seed) % 3000);

        if live[slot] == null {
            alignment := alignments[cast(s64) (tlsf_edge_next(*seed) % alignments.count)];
            block := allocate_aligned(*tlsf, size, alignment);

            if block {
                expect((cast(u64) block & cast(u64) (alignment - 1)) == 0, tprint("aligned to %", alignment));
                expect(allocation_size(block) >= size, "big enough");
                memset(block, cast(u8) slot, size);
            }

            live[slot] = block;
            sizes[slot] = size;
        } else {
            for 0..sizes[slot] - 1 expect_equal((cast(*u8) live[slot])[it], cast(u8) slot);
            free(*tlsf, live[slot]);
            live[slot] = null;
        }

        if step % 200 == 0 require(check(*tlsf), tprint("step %", step));
    }

    for live free(*tlsf, it);

    expect(check(*tlsf), "consistent at the end");
    expect_equal(statistics(*tlsf).free_blocks, 1);
    expect_equal(statistics(*tlsf).used_blocks, 0);
} @test

shrinking_and_growing_in_place :: () {
    storage: [4096] u8;
    tlsf: Tlsf;

    require(init_in_memory(*tlsf, storage.data, storage.count));

    block := cast(*u8) allocate(*tlsf, 1000);
    for 0..999 block[it] = cast(u8) (it % 256);

    shrunk := cast(*u8) resize(*tlsf, block, 100);

    expect(shrunk == block, "shrinks in place");
    for 0..99 expect_equal(shrunk[it], cast(u8) (it % 256));

    expect(statistics(*tlsf).free_blocks == 1 && statistics(*tlsf).used_blocks == 1, "the tail is free again");
    expect(check(*tlsf), "consistent after shrinking");

    tiny := cast(*u8) resize(*tlsf, shrunk, 0);

    expect(tiny == shrunk, "shrinks to nothing in place");
    expect(check(*tlsf), "consistent after shrinking to nothing");

    grown := cast(*u8) resize(*tlsf, tiny, 3000);

    expect(grown == tiny, "grows over the freed tail");
    expect(check(*tlsf), "consistent after growing");
    expect(resize(*tlsf, grown, 100000) == null, "no room");
    expect(allocation_size(grown) >= 3000, "the block is still valid after a failed resize");
} @test

allocator_modes :: () {
    storage: [4096] u8;
    tlsf: Tlsf;

    require(init_in_memory(*tlsf, storage.data, storage.count, true));

    name: string;
    caps := cast(u64) tlsf_proc(.CAPS, 0, 0, *name, *tlsf);

    expect(caps & cast(u64) Allocator_Caps.MULTIPLE_THREADS != 0, "thread safe instances say so");
    expect(caps & cast(u64) Allocator_Caps.FREE != 0, "frees");
    expect_equal(name, "Extensions/Allocators.Tlsf");

    plain: Tlsf;
    plain_storage: [512] u8;

    require(init_in_memory(*plain, plain_storage.data, plain_storage.count));
    plain_caps := cast(u64) tlsf_proc(.CAPS, 0, 0, null, *plain);

    expect(plain_caps & cast(u64) Allocator_Caps.MULTIPLE_THREADS == 0, "plain instances do not");

    block := tlsf_proc(.ALLOCATE, 100, 0, null, *tlsf);

    require(block != null);
    expect(tlsf_proc(.IS_THIS_YOURS, 0, 0, block, *tlsf) != null, "own block");
    local: int;

    expect(tlsf_proc(.IS_THIS_YOURS, 0, 0, *local, *tlsf) == null, "foreign block");
    expect(tlsf_proc(.IS_THIS_YOURS, 0, 0, null, *tlsf) == null, "null");
    expect(tlsf_proc(.RESIZE, 200, 100, block, *tlsf) != null, "resize");
    expect(tlsf.lock == 0, "the lock is released after each call");

    tlsf_proc(.FREE, 0, 0, block, *tlsf);
    expect_equal(statistics(*tlsf).used_blocks, 0);
} @test
