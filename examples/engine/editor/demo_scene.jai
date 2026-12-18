// A small procedural scene for the editor to open with: a walkable floor, a camp fire, a few shapes (one pair parented
// under a spinning root), a sun, a lamp and a camera. No files are needed.

// Fills the game's world with the demo scene.
load_demo_scene :: (game: *Game) {
    world := *game.world;

    floor := spawn_shape(game, .PLANE, .{ 0, 0, 0 }, .{ 0.35, 0.4, 0.38, 1 }, 0.9, 0, .{ 3, 1, 3 });

    set_name(game, floor, "Floor");
    add(world, floor, Nav_Surface.{}); // walkable when the navigation mesh is baked
    add(world, floor, Rigid_Body.{ kind = .STATIC }); // so the crate and the ball land on it in play
    add(world, floor, Collider.{ size = .{ 10, 0.2, 10 }, offset = .{ 0, -0.1, 0 } });

    fire := spawn_particles(game, .FIRE, .{ -3.5, 0, 2.5 });

    set_name(game, fire, "Campfire");

    crate := spawn_shape(game, .BOX, .{ -2, 0.5, 0 }, .{ 0.85, 0.35, 0.2, 1 }, 0.6);

    set_name(game, crate, "Crate");
    add(world, crate, Rigid_Body.{});
    add(world, crate, Collider.{});

    ball := spawn_shape(game, .SPHERE, .{ 2, 0.5, 0 }, .{ 0.9, 0.9, 0.95, 1 }, 0.25, 0.8);

    set_name(game, ball, "Ball");
    add(world, ball, Rigid_Body.{});
    add(world, ball, Collider.{ shape = .SPHERE, radius = 0.5 });

    root := spawn_with(world, Name.{ intern("Rotor") }, Transform.{ position = .{ 0, 1.5, -2 } }, Spin.{ speed = 0.8 });

    arm_a := spawn_shape(game, .CAPSULE, .{ 1.5, 0, 0 }, .{ 0.3, 0.6, 0.9, 1 }, 0.4);

    set_name(game, arm_a, "Arm A");
    set_parent(world, arm_a, root);

    arm_b := spawn_shape(game, .TORUS, .{ -1.5, 0, 0 }, .{ 0.9, 0.8, 0.2, 1 }, 0.3, 0.9);

    set_name(game, arm_b, "Arm B");
    set_parent(world, arm_b, root);

    sun := spawn_sun(game);

    set_name(game, sun, "Sun");

    lamp := spawn_light(game, .{ 0, 3, 2 }, .{ 1, 0.7, 0.4, 1 }, 6, 12);

    set_name(game, lamp, "Lamp");

    camera := spawn_camera(game, .{ 0, 3, 8 }, .{ 0, 0.5, 0 });

    set_name(game, camera, "Main Camera");

    update_world_matrices(world);
}
