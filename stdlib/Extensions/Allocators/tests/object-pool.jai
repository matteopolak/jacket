// The object pool: allocation and reuse, exhaustion, double and foreign frees, alignment, reset, and the allocator
// procedure.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Allocators";

Entity :: struct {
    id: s64 = -1;
    health: float32 = 100;
    alive: bool = true;
}

allocates_defaults_and_reuses_slots :: () {
    pool: Object_Pool(Entity);

    require(init(*pool, 3));
    defer free(*pool);

    a := allocate(*pool);
    b := allocate(*pool);
    c := allocate(*pool);

    require(a != null && b != null && c != null);
    expect(a != b && b != c && a != c, "distinct slots");
    expect_equal(a.id, -1);
    expect_equal(a.health, cast(float32) 100);
    expect(a.alive, "defaults applied");
    expect(allocate(*pool) == null, "full");

    a.id = 7;
    expect(free(*pool, a), "freed");
    expect(allocate(*pool) == a, "the newest free slot is reused");
    expect_equal(a.id, -1, "reused slots are reset to defaults");
    expect(allocate(*pool) == null, "still full");

    stats := statistics(*pool);

    expect_equal(stats.capacity, 3);
    expect_equal(stats.live, 3);
    expect_equal(stats.high_water, 3);
    expect_equal(stats.slot_size, 16);
} @test

rejects_double_and_foreign_frees :: () {
    pool: Object_Pool(s64);

    require(init(*pool, 4));
    defer free(*pool);

    a := allocate(*pool);
    other: s64;

    expect(!free(*pool, null), "null is ignored");
    expect(!free(*pool, *other), "a pointer from elsewhere");
    expect(!free(*pool, a + 1), "inside a slot is not a slot");
    expect(free(*pool, a));
    expect(!free(*pool, a), "double free");
    expect(!owns(*pool, a), "no longer live");
    expect(!free(*pool, a + 3), "a slot that was never handed out");
    expect_equal(statistics(*pool).live, 0);
} @test

slots_are_aligned_and_do_not_overlap :: () {
    Wide :: struct {
        a, b: s64;
        c: u8;
    } // 17 bytes of data, a 24-byte slot

    pool: Object_Pool(Wide);

    require(init(*pool, 20));
    defer free(*pool);

    expect_equal(statistics(*pool).slot_size, 24);

    previous: *Wide;

    for 0..19 {
        slot := allocate(*pool);

        require(slot != null);
        expect_equal((cast(u64) slot) % 8, 0);
        if previous expect_equal((cast(*u8) slot) - (cast(*u8) previous), 24);

        previous = slot;
    }

    Small :: struct {
        flag: u8;
    }

    small: Object_Pool(Small);

    require(init(*small, 4));
    defer free(*small);
    expect_equal(statistics(*small).slot_size, 8);

    Vector :: struct {
        x, y, z, w: float32;
    }

    vectors: Object_Pool(Vector);

    require(init(*vectors, 4));
    defer free(*vectors);
    expect_equal((cast(u64) allocate(*vectors)) % 16, 0);
} @test

init_in_memory_fits_slots_and_bitmap :: () {
    storage: [1000] u8;
    pool: Object_Pool(s64);

    capacity := init_in_memory(*pool, storage.data + 3, 500);

    expect(capacity > 50 && capacity <= 62, tprint("capacity %", capacity));
    expect_equal(statistics(*pool).capacity, capacity);

    first: *s64;
    last: *s64;

    for 1..capacity {
        last = allocate(*pool);
        require(last != null);
        if !first first = last;
        expect(cast(*u8) last >= storage.data + 3 && cast(*u8) (last + 1) <= storage.data + 503, "slot lies inside the memory");
    }

    expect(allocate(*pool) == null);
    expect(free(*pool, first) && free(*pool, last));

    tiny: Object_Pool(s64);

    expect_equal(init_in_memory(*tiny, storage.data, 7), 0);
    expect(allocate(*tiny) == null, "no slots");

    empty: Object_Pool(s64);

    expect_equal(init_in_memory(*empty, storage.data, 0), 0);

    // Memory that ends before its first 16-byte boundary.
    short: Object_Pool(s64);
    one_past_boundary := storage.data + 17 - (cast(u64) storage.data) % 16;

    expect_equal(init_in_memory(*short, one_past_boundary, 7), 0);
    expect(allocate(*short) == null, "no slots");
} @test

init_rejects_unusable_capacities :: () {
    pool: Object_Pool(s64);

    expect(!init(*pool, 0));
    expect(!init(*pool, -1));
    expect(!init(*pool, 1 << 41));
    expect(init(*pool, 1));
    free(*pool);
    expect(init(*pool, 1), "free leaves the pool ready for init again");
    free(*pool);
} @test

reset_frees_everything :: () {
    pool: Object_Pool(s64);

    require(init(*pool, 5));
    defer free(*pool);

    items: [5] *s64;

    for 0..4 items[it] = allocate(*pool);

    free(*pool, items[2]);
    reset(*pool);

    stats := statistics(*pool);

    expect_equal(stats.live, 0);
    expect_equal(stats.high_water, 5);
    expect(!owns(*pool, items[0]), "old objects are gone");
    expect(!free(*pool, items[0]), "freeing an object from before the reset");

    for 0..4 expect(allocate(*pool) != null);

    expect(allocate(*pool) == null);
} @test

backs_context_allocator :: () {
    pool: Object_Pool(Entity);

    require(init(*pool, 2));
    defer free(*pool);

    push_allocator(as_allocator(*pool));

    first := New(Entity);
    second := New(Entity);

    expect(first != null && second != null, "slots by size class");
    expect(allocate(*pool) == null, "exhausted");
    expect(owns(*pool, first));

    free(first);
    expect_equal(statistics(*pool).live, 1);

    allocator := as_allocator(*pool);

    expect(allocator.proc(.ALLOCATE, 100, 0, null, allocator.data) == null, "too big for a slot");
    expect(allocator.proc(.RESIZE, 8, 0, second, allocator.data) == second, "within the slot");
    expect(allocator.proc(.RESIZE, 100, 0, second, allocator.data) == null, "past the slot");
    expect(allocator.proc(.IS_THIS_YOURS, 0, 0, second, allocator.data) != null);
    expect(allocator.proc(.IS_THIS_YOURS, 0, 0, first, allocator.data) == null, "freed");
} @test

pool_init_gives_exactly_the_capacity_asked_for :: () {
    for capacity: s64.[1, 2, 3, 7, 100] {
        small: Object_Pool(s32);
        odd: Object_Pool(Entity);
        bytes: Object_Pool(u8);

        require(init(*small, capacity) && init(*odd, capacity) && init(*bytes, capacity));
        expect_equal(statistics(*small).capacity, capacity);
        expect_equal(statistics(*odd).capacity, capacity);
        expect_equal(statistics(*bytes).capacity, capacity);
        free(*small);
        free(*odd);
        free(*bytes);
    }
} @test
