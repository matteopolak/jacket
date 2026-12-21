// Tests for the generations of body and joint handles.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Physics";

physics_body_slot_retires_before_its_generation_wraps :: (t: *Test) {
    world := create_world();

    defer close(world);
    world.generation_limit = 2;
    shape := create_shape_sphere(world, 0.5);

    first := add_body(world, .{ shape = shape });

    remove_body(world, first);

    // The second use of the slot reaches the limit, so releasing it retires the slot.
    second := add_body(world, .{ shape = shape });

    expect(second.index == first.index && second.generation == 2);
    remove_body(world, second);

    third := add_body(world, .{ shape = shape });

    expect(third.index != second.index, "a retired slot is not reused");
    expect(!is_valid(world, first) && !is_valid(world, second), "stale handles stay stale");
    expect(is_valid(world, third));
} @test

physics_joint_slot_retires_before_its_generation_wraps :: (t: *Test) {
    world := create_world();

    defer close(world);
    world.generation_limit = 2;
    shape := create_shape_sphere(world, 0.5);
    a := add_body(world, .{ shape = shape });
    b := add_body(world, .{ shape = shape, position = .{ 1, 0, 0 } });

    first := add_joint(world, joint_ball(a, b, .{ 0.5, 0, 0 }));

    remove_joint(world, first);

    second := add_joint(world, joint_ball(a, b, .{ 0.5, 0, 0 }));

    expect(second.index == first.index && second.generation == 2);
    remove_joint(world, second);

    third := add_joint(world, joint_ball(a, b, .{ 0.5, 0, 0 }));

    expect(third.index != second.index, "a retired slot is not reused");
    expect(joint_count(world) == 1);
    expect_near(get_joint_value(world, first), 0, 0.0001);
    expect_near(get_joint_value(world, second), 0, 0.0001);
} @test
