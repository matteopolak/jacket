// Fires balls at a target: on Space, and by itself every `interval` seconds. Each ball is an
// ordinary rigid body that removes itself later (Lifetime). The aim is a raycast against the
// physics world, drawn as a debug line, so the shot goes where the line ends.
Launcher :: struct @Script {
    target: Vec3 = .{ 0, 1, -8 };
    speed: float = 14; @range(1,60)
    interval: float = 2.5; @range(0,30) // seconds between automatic shots (0: only on Space)
    radius: float = 0.3; @range(0.05,2)
    colour: Color = .{ 0.95, 0.35, 0.2, 1 };
    clock: float;
}

update :: (launcher: *Launcher, entity: Entity, game: *Game, dt: float) {
    origin := world_position(*game.world, entity);
    aim := normalize_or_zero(launcher.target - origin);

    hit := raycast(game, origin, aim, 100, .{ ignore = entity });
    end := ifx hit.hit then hit.point else origin + aim * 100;

    line(*game.debug, origin, end, ifx hit.hit then Color.{ 1, 0.3, 0.2, 1 } else Color.{ 0.6, 0.6, 0.6, 1 });

    launcher.clock += dt;
    fire := key_pressed(*game.input, .SPACE) || key_pressed(*game.input, .PAD_A);

    if launcher.interval > 0 && launcher.clock >= launcher.interval fire = true;
    if !fire return;

    launcher.clock = 0;

    ball := spawn_shape(game, .SPHERE, origin, launcher.colour, 0.3, 0.0, Vec3.{ 1, 1, 1 } * (launcher.radius * 2));

    add(*game.world, ball, Rigid_Body.{ restitution = 0.35, continuous = true });
    add(*game.world, ball, Collider.{ shape = .SPHERE, radius = 0.5 });
    add(*game.world, ball, Lifetime.{ seconds = 10 });

    set_linear_velocity(game, ball, aim * launcher.speed);
}
