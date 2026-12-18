#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Physics";

physics_pair_count_matches_brute_force :: (t: *Test) {
    world := create_world(.{ gravity = .{ 0, 0, 0 } });

    defer close(world);
    rng := Prng.{ state = 11 };

    ball := create_shape_sphere(world, 1);
    box := create_shape_box(world, .{ 1, 0.5, 1.5 });
    ids: [..] Body_Id;

    defer array_free(ids);

    // Close enough that many pairs overlap.
    for 0..149 {
        p := Vec3.{ next_range(*rng, -12, 12), next_range(*rng, -12, 12), next_range(*rng, -12, 12) };
        shape := ifx it % 2 == 0 then ball else box;
        array_add(*ids, add_body(world, .{ shape = shape, position = p, rotation = quat_euler(next_float(*rng), next_float(*rng), 0) }));
    }

    margin := world.settings.contact_margin;
    expected := 0;

    for i: 0..ids.count - 1 for j : i + 1..ids.count - 1 {
        if overlaps(inflate(get_aabb(world, ids[i]), margin), get_aabb(world, ids[j])) expected += 1;
    }

    step_once(world);
    expect_equal(world.stats.pairs_overlapping, expected);
    expect(expected > 20, tprint("only % pairs; the test needs more overlap", expected));

    // The tree found a fraction of the n * (n - 1) / 2 pairs a brute-force pass tests.
    expect(world.stats.pairs_tested >= expected);
    expect(world.stats.pairs_tested < 150 * 149 / 2, tprint("% candidate pairs", world.stats.pairs_tested));
} @test

// Moving, removing and adding bodies keeps the broadphase exact: after many edits the pairs it finds
// are still the ones a brute-force pass finds.
physics_pairs_stay_exact_through_moves_and_removals :: (t: *Test) {
    world := create_world(.{ gravity = .{ 0, 0, 0 } });

    defer close(world);
    rng := Prng.{ state = 23 };

    ball := create_shape_sphere(world, 1);
    ids: [..] Body_Id;

    defer array_free(ids);

    random_spot :: (rng: *Prng) -> Vec3 {
        return .{ next_range(rng, -10, 10), next_range(rng, -10, 10), next_range(rng, -10, 10) };
    }

    for 0..99 array_add(*ids, add_body(world, .{ shape = ball, position = random_spot(*rng) }));

    for round: 0..4 {
        for 0..199 set_position(world, ids[next_int(*rng, 0, ids.count - 1)], random_spot(*rng));

        for 0..9 {
            k := next_int(*rng, 0, ids.count - 1);
            remove_body(world, ids[k]);
            ids[k] = add_body(world, .{ shape = ball, position = random_spot(*rng) });
        }

        margin := world.settings.contact_margin;
        expected := 0;

        for i: 0..ids.count - 1 for j : i + 1..ids.count - 1 {
            if overlaps(inflate(get_aabb(world, ids[i]), margin), get_aabb(world, ids[j])) expected += 1;
        }

        step_once(world);
        expect_equal(world.stats.pairs_overlapping, expected);
    }
} @test

physics_pairs_are_sorted_and_layers_filter :: (t: *Test) {
    world := create_world(.{ gravity = .{ 0, 0, 0 } });

    defer close(world);
    ball := create_shape_sphere(world, 1);

    // Three overlapping balls: layers 1, 2, 2 with masks that let only 1-2 and 1-3 collide.
    _ := add_body(world, .{ shape = ball, position = .{ 0, 0, 0 }, layer = 1, mask = 2 });
    _ := add_body(world, .{ shape = ball, position = .{ 1, 0, 0 }, layer = 2, mask = 1 });
    _ := add_body(world, .{ shape = ball, position = .{ 0, 1, 0 }, layer = 2, mask = 3 });

    step_once(world);
    expect_equal(world.stats.pairs_overlapping, 2);

    for 0..world.manifolds.count - 2 {
        m := world.manifolds[it];
        n := world.manifolds[it + 1];
        expect(m.a < n.a || (m.a == n.a && m.b <= n.b));
    }
} @test
