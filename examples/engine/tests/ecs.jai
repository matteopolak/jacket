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
