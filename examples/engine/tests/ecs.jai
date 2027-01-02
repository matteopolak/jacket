#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

Pos :: struct {
    x, y: float;
}

Vel :: struct {
    x, y: float;
}

Hit_Points :: struct @Replicated {
    hp: float = 100;
}

Frozen :: struct {}

ecs_spawn_add_remove :: (t: *Test) {
    world: World;

    defer free(*world);
    a := spawn_with(*world, Pos.{ 1, 2 });
    b := spawn(*world);

    add(*world, b, Hit_Points.{});
    assert(get(*world, b, Hit_Points).hp == 100);
    add(*world, a, Vel.{ 3, 4 });
    assert(get(*world, a, Pos).x == 1 && get(*world, a, Vel).y == 4);
    remove_component(*world, a, Pos);
    assert(!has(*world, a, Pos) && has(*world, a, Vel));
    assert((component_info(Hit_Points).flags & .REPLICATED) != 0);
    add(*world, a, Frozen.{});
    assert(has(*world, a, Frozen));
    despawn(*world, a);
    c := spawn(*world);

    assert(c.index == a.index && c.generation != a.generation);
    assert(!alive(*world, a) && get(*world, a, Vel) == null);
} @test

ecs_query_batches :: (t: *Test) {
    world: World;

    defer free(*world);

    for i: 0..999 {
        e := spawn_with(*world, Pos.{}, Vel.{ 1, cast(float) i });
        if i % 3 == 0 add(*world, e, Frozen.{});
    }

    tables := 0;

    for view: query(*world, .[Pos, Vel], without = .[Frozen]) {
        tables += 1;
        pos := column(view, Pos);
        vel := column(view, Vel);
        for *pos it.x += vel[it_index].x;
    }

    assert(tables == 1);
    assert(count(query(*world, .[Pos])) == 1000);
    moved := 0;
    for view: query(*world, .[Pos]) for column(view, Pos) if it.x == 1 moved += 1;

    assert(moved == 666);
    // Moving between archetypes happens once per entity; later queries allocate nothing.
    growths := world.stats.column_growths;

    for 1..10 for view: query(*world, .[Pos, Vel]) for *column(view, Pos) it.y += 1;

    assert(world.stats.column_growths == growths);
} @test

ecs_deferred_commands :: (t: *Test) {
    world: World;

    defer free(*world);
    for 0..9 spawn_with(*world, Pos.{});
    for view: query(*world, .[Pos]) for e : entities(view) if e.index % 2 == 0 queue_despawn(*world, e);

    assert(entity_count(*world) == 10);
    flush(*world);
    assert(entity_count(*world) == 5);
} @test

// An add moves rows and may replace a table's memory, and its arguments can name either.
ecs_add_takes_arguments_that_live_in_the_tables_it_moves :: (t: *Test) {
    world: World;

    defer free(*world);

    // The handle read from the table the entity is leaving, where the last row takes its place.
    first := spawn_with(*world, Pos.{ 1, 0 });
    last := spawn_with(*world, Pos.{ 2, 0 });

    for view: query(*world, .[Pos], .[Vel]) {
        list := entities(view);
        stored := *list[0];
        vel := component_id(Vel);
        add_raw(*world, stored.*, vel, null);
    }

    expect(has(*world, first, Vel) && !has(*world, last, Vel));

    for view: query(*world, .[Pos, Vel]) remove_component(*world, entities(view)[0], Vel);

    expect(!has(*world, first, Vel) && alive(*world, last));

    // Despawning through a stored handle frees that entity's slot, not the one that took its row.
    for view: query(*world, .[Pos]) {
        stored := *entities(view)[0];
        gone := stored.*;

        despawn(*world, stored.*);
        next := spawn(*world);

        expect_equal(next.index, gone.index);
    }

    // A value read from the table the entity is joining, which is full and grows.
    table: [16] Entity;

    for *table it.* = spawn_with(*world, Hit_Points.{ 100 + cast(float) it_index });

    extra := spawn(*world);

    add(*world, extra, get(*world, table[0], Hit_Points).*);
    expect_equal(get(*world, extra, Hit_Points).hp, 100.0);
} @test

// Components that own arrays: nested in a struct and in a fixed array.
Bag_Pocket :: struct {
    items: [..] s32;
}

Bag :: struct {
    pockets: [..] Bag_Pocket;
    hidden: [2] Bag_Pocket;
}

// The world's allocator, counting the allocations that are still live.
Live_Count :: struct {
    backing: Allocator;
    live: s64;
}

live_count_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    count := cast(*Live_Count) data;

    if mode == .ALLOCATE count.live += 1;
    if mode == .RESIZE && !old_memory count.live += 1;
    if mode == .FREE && old_memory count.live -= 1;

    return count.backing.proc(mode, requested_size, old_size, old_memory, count.backing.data);
}

test_bag :: () -> Bag {
    bag: Bag;
    pocket: Bag_Pocket;

    array_add(*pocket.items, 1, 2, 3);
    array_add(*bag.pockets, pocket);
    array_add(*bag.hidden[1].items, 4);

    return bag;
}

free_test_bag :: (bag: *Bag) {
    for bag.pockets array_free(it.items);
    for bag.hidden array_free(it.items);
    array_free(bag.pockets);
}

ecs_world_owns_component_arrays :: (t: *Test) {
    count := Live_Count.{ backing = context.allocator };
    world: World;
    world.allocator = .{ live_count_proc, *count };

    bag := test_bag();

    defer free_test_bag(*bag);

    // One round first, so the world's tables are made before counting.
    e := spawn(*world);

    add(*world, e, bag);
    add(*world, e, Pos.{});
    remove_component(*world, e, Bag);
    queue_add(*world, e, Pos.{});
    queue_despawn(*world, e);
    flush(*world);
    e = spawn(*world);
    queue_add(*world, e, bag);
    queue_despawn(*world, e);
    flush(*world);
    before := count.live;

    // `add` stores a copy: the pockets, their items and the hidden items.
    e = spawn(*world);
    add(*world, e, bag);
    stored := get(*world, e, Bag);

    expect(stored.pockets.data != bag.pockets.data && stored.pockets[0].items.data != bag.pockets[0].items.data);
    expect_equal(count.live, before + 3);
    bag.pockets[0].items[0] = 9;
    expect_equal(stored.pockets[0].items[0], 1);

    // Overwriting frees what was there, also when the value is the stored one itself.
    add(*world, e, bag);
    add(*world, e, get(*world, e, Bag).*);
    expect_equal(count.live, before + 3);
    expect_equal(get(*world, e, Bag).pockets[0].items[0], 9);

    // Moving the entity to another table moves the arrays with it.
    add(*world, e, Pos.{});
    expect_equal(count.live, before + 3);
    remove_component(*world, e, Bag);
    expect_equal(count.live, before);

    add(*world, e, bag);
    despawn(*world, e);
    expect_equal(count.live, before);

    e = spawn(*world);
    add(*world, e, bag);
    clear(*world);
    expect_equal(count.live, before);

    // A queued add holds its own copy until `flush`, and drops it when the entity is gone by then.
    e = spawn(*world);
    queued := test_bag();

    queue_add(*world, e, queued);
    free_test_bag(*queued);
    flush(*world);
    expect_equal(get(*world, e, Bag).pockets[0].items[2], 3);
    queue_despawn(*world, e);
    queue_add(*world, e, bag);
    flush(*world);
    expect_equal(count.live, before);

    e = spawn(*world);
    add(*world, e, bag);
    free(*world);
    expect_equal(count.live, 0);
} @test

#scope_file

Noted_Knob :: struct {
    level: float; @Range(1, 9)
    old_spelling: float; @range(2,3)
    wrong: float; @Range(1)
    secret: int; @hidden
}

#scope_export

member_notes_are_read_by_name_in_any_style :: (t: *Test) {
    info := cast(*Type_Info_Struct) type_info(Noted_Knob);
    low, high, found := member_range(*info.members[0]);

    expect(found && low == 1 && high == 9);

    low, high, found = member_range(*info.members[1]);

    expect(found && low == 2 && high == 3);

    // Half a range is no range.
    _, _, found = member_range(*info.members[2]);

    expect(!found);
    expect(member_has_note(*info.members[3], "Hidden"));
    expect(member_has_note(*info.members[0], "range"));
} @test
