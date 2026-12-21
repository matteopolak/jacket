// The handle pool: stale handles, dense iteration, swap removal, exhaustion, generation retirement, reset, and
// handles that belong to another pool.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Allocators";

Enemy :: struct {
    name: string;
    health: s32;
}

adds_gets_and_removes :: () {
    pool: Handle_Pool(Enemy);

    require(init(*pool, 4));
    defer free(*pool);

    a, item := add(*pool, .{ "orc", 30 });

    require(item != null);
    expect_equal(item.health, 30);

    b, _ := add(*pool, .{ "elf", 20 });

    expect(a != b, "distinct handles");
    expect_equal(get(*pool, a).name, "orc");
    expect_equal(get(*pool, b).name, "elf");
    expect(contains(*pool, a) && contains(*pool, b));

    expect(release(*pool, a));
    expect(!release(*pool, a), "second removal");
    expect(get(*pool, a) == null, "stale handle");
    expect(!contains(*pool, a));
    expect_equal(get(*pool, b).health, 20);
    expect_equal(statistics(*pool).count, 1);
} @test

null_and_foreign_handles_are_rejected :: () {
    pool: Handle_Pool(s64);
    other: Handle_Pool(s64);

    require(init(*pool, 4));
    require(init(*other, 4));
    defer free(*pool);
    defer free(*other);

    expect(get(*pool, .{}) == null, "the zero handle");
    expect(!release(*pool, .{}));
    expect(get(*pool, .{ 0, 1 }) == null, "a slot that was never used");
    expect(get(*pool, .{ 99, 1 }) == null, "an index past the capacity");
    expect(get(*pool, .{ 4294967295, 4294967295 }) == null, "the greatest values");

    handle, _ := add(*pool, 5);

    expect(get(*pool, .{ handle.index, handle.generation + 1 }) == null, "the wrong generation");
    expect(get(*pool, .{ handle.index, handle.generation - 1 }) == null, "an earlier generation");
    expect(get(*other, handle) == null, "another pool that never used the slot");
} @test

slot_reuse_changes_the_generation :: () {
    pool: Handle_Pool(s64);

    require(init(*pool, 1));
    defer free(*pool);

    first, _ := add(*pool, 1);

    release(*pool, first);

    second, item := add(*pool, 2);

    require(item != null);
    expect_equal(second.index, first.index);
    expect(second.generation != first.generation, "same slot, new generation");
    expect(get(*pool, first) == null, "the old handle stays stale");
    expect_equal(get(*pool, second).*, 2);

    for 1..50 {
        release(*pool, second);
        previous := second;

        second, _ = add(*pool, it);
        expect(get(*pool, previous) == null);
        expect(get(*pool, second) != null);
    }
} @test

fills_up_and_recovers :: () {
    pool: Handle_Pool(s64);

    require(init(*pool, 3));
    defer free(*pool);

    handles: [3] Handle(s64);

    for 0..2 {
        handle, item := add(*pool, it * 10);
        require(item != null);
        handles[it] = handle;
    }

    full, none := add(*pool, 99);

    expect(is_null(full) && none == null, "full");
    expect(release(*pool, handles[1]));

    again, item := add(*pool, 77);

    require(item != null);
    expect_equal(item.*, 77);
    expect_equal(again.index, handles[1].index);
    expect_equal(statistics(*pool).high_water, 3);
} @test

removal_keeps_items_dense_and_handles_valid :: () {
    pool: Handle_Pool(s64);

    require(init(*pool, 8));
    defer free(*pool);

    handles: [6] Handle(s64);

    for 0..5 handles[it], _ = add(*pool, 100 + it);

    release(*pool, handles[1]);
    release(*pool, handles[4]);

    view := items(*pool);

    expect_equal(view.count, 4);

    total: s64;
    for view total += it;

    expect_equal(total, 100 + 102 + 103 + 105);

    for *view {
        expect(get(*pool, handle_at(*pool, it_index)) == it, "a handle leads back to its item");
    }

    for i: 0..5 {
        if i == 1 || i == 4 continue;
        expect_equal(get(*pool, handles[i]).*, 100 + i);
    }
} @test

removing_while_looping_from_the_end :: () {
    pool: Handle_Pool(s64);

    require(init(*pool, 10));
    defer free(*pool);

    for 0..9 add(*pool, it);

    for < 0..statistics(*pool).count - 1 {
        position := it;
        if (get(*pool, handle_at(*pool, position)).*) % 2 == 0 release(*pool, handle_at(*pool, position));
    }

    expect_equal(statistics(*pool).count, 5);
    for items(*pool) expect(it % 2 == 1);
} @test

slots_retire_before_the_generation_wraps :: () {
    pool: Handle_Pool(s64);

    pool.generation_limit = 7; // a slot serves items with generations 1, 3, 5 and 7

    require(init(*pool, 2));
    defer free(*pool);

    stale: [..] Handle(s64);

    defer array_free(stale);

    // Slot 0 is the only one in use, so it serves four items and retires on the fourth removal.
    for 1..4 {
        handle, item := add(*pool, it);

        require(item != null);
        expect_equal(handle.index, 0, tprint("use % of the slot", it));
        release(*pool, handle);
        array_add(*stale, handle);
    }

    expect_equal(statistics(*pool).retired, 1);

    next, _ := add(*pool, 9);

    expect_equal(next.index, 1, "the retired slot is skipped");

    for stale expect(get(*pool, it) == null, tprint("stale handle % stays dead", it_index));

    // Churn the second slot through its whole life too.
    release(*pool, next);

    for 1..3 {
        handle, _ := add(*pool, 0);
        release(*pool, handle);
        array_add(*stale, handle);
    }

    stats := statistics(*pool);

    expect_equal(stats.retired, 2);

    exhausted, none := add(*pool, 1);

    expect(is_null(exhausted) && none == null, "every slot has retired");

    for stale expect(get(*pool, it) == null, tprint("handle % never becomes valid again", it_index));

    expect(get(*pool, .{}) == null);
} @test

an_even_or_zero_limit_is_rounded_down :: () {
    pool: Handle_Pool(s64);

    pool.generation_limit = 4; // as 3

    require(init(*pool, 1));
    defer free(*pool);

    for 1..2 {
        handle, item := add(*pool, 1);
        require(item != null, tprint("use %", it));
        release(*pool, handle);
    }

    expect_equal(statistics(*pool).retired, 1);

    zero: Handle_Pool(s64);

    zero.generation_limit = 0; // as 1: each slot serves one item
    require(init(*zero, 2));
    defer free(*zero);

    first, _ := add(*zero, 1);

    release(*zero, first);
    expect_equal(statistics(*zero).retired, 1);
} @test

reset_makes_every_handle_stale :: () {
    pool: Handle_Pool(s64);

    require(init(*pool, 3));
    defer free(*pool);

    handles: [3] Handle(s64);

    for 0..2 handles[it], _ = add(*pool, it);

    reset(*pool);
    reset(*pool); // empty, twice

    expect_equal(statistics(*pool).count, 0);
    expect_equal(items(*pool).count, 0);

    for handles expect(get(*pool, it) == null);

    for 0..2 {
        handle, item := add(*pool, 5);
        require(item != null);
        expect(handle != handles[0] && handle != handles[1] && handle != handles[2], "new handles differ from the old ones");
    }
} @test

init_in_memory_and_limits :: () {
    storage: [1024] u8;
    pool: Handle_Pool(s64);

    capacity := init_in_memory(*pool, storage.data + 5, 700);

    expect(capacity > 30 && capacity <= 43, tprint("capacity %", capacity));

    for 1..capacity {
        _, item := add(*pool, it);
        require(item != null);
        expect(cast(*u8) (item + 1) <= storage.data + 705 && cast(*u8) item >= storage.data + 5, "inside the memory");
        expect((cast(u64) item) % 8 == 0);
    }

    none, _ := add(*pool, 0);

    expect(is_null(none), "full");

    tiny: Handle_Pool(s64);

    expect_equal(init_in_memory(*tiny, storage.data, 10), 0);
    none, _ = add(*tiny, 1);
    expect(is_null(none), "no slots");

    // Memory that ends before its first 16-byte boundary.
    short: Handle_Pool(s64);
    one_past_boundary := storage.data + 17 - (cast(u64) storage.data) % 16;

    expect_equal(init_in_memory(*short, one_past_boundary, 7), 0);
    none, _ = add(*short, 1);
    expect(is_null(none), "no slots");

    unusable: Handle_Pool(s64);

    expect(!init(*unusable, 0));
    expect(!init(*unusable, -3));
    expect(!init(*unusable, 4294967295));
    expect(init(*unusable, 1));
    free(*unusable);
    expect(init(*unusable, 1), "free leaves the pool ready for init again");
    free(*unusable);
} @test

zero_sized_items :: () {
    Marker :: struct {}

    pool: Handle_Pool(Marker);

    require(init(*pool, 3));
    defer free(*pool);

    a, _ := add(*pool, .{});
    b, _ := add(*pool, .{});

    expect(a != b);
    expect(release(*pool, a) && contains(*pool, b));
} @test

init_gives_exactly_the_capacity_asked_for :: () {
    for capacity: s64.[1, 2, 3, 7, 100] {
        small: Handle_Pool(s32);
        odd: Handle_Pool(Enemy);
        bytes: Handle_Pool(u8);

        require(init(*small, capacity) && init(*odd, capacity) && init(*bytes, capacity));
        expect_equal(statistics(*small).capacity, capacity);
        expect_equal(statistics(*odd).capacity, capacity);
        expect_equal(statistics(*bytes).capacity, capacity);
        free(*small);
        free(*odd);
        free(*bytes);
    }
} @test
