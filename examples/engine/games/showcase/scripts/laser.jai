// A sweeping laser: it turns about the y axis, and each frame a raycast finds what it hits. A
// debug line shows the beam and a small box marks the hit point. Debug drawing lasts one frame
// and never touches the scene, so it is the quickest way to see what a query returns.
Laser :: struct @Script {
    range: float = 12; @range(1,100)
    speed: float = 40; @range(-360,360) // degrees per second
    angle: float;
}

update :: (laser: *Laser, entity: Entity, game: *Game, dt: float) {
    laser.angle += laser.speed * dt * PI / 180;

    origin := world_position(*game.world, entity);
    direction := Vec3.{ cos(laser.angle), 0, sin(laser.angle) };

    hit := raycast(game, origin, direction, laser.range, .{ ignore = entity });

    if !hit.hit {
        line(*game.debug, origin, origin + direction * laser.range, .{ 0.3, 0.9, 1, 1 });
        return;
    }

    line(*game.debug, origin, hit.point, .{ 1, 0.2, 0.2, 1 });
    box(*game.debug, .{ hit.point - Vec3.{ 1, 1, 1 } * 0.08, hit.point + Vec3.{ 1, 1, 1 } * 0.08 }, .{ 1, 1, 0.2, 1 });
    line(*game.debug, hit.point, hit.point + hit.normal * 0.5, .{ 0.2, 1, 0.3, 1 });
}
