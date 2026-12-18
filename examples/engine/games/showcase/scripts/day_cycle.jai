// Turns a directional light through the day: the sun rises, climbs, sets and the light goes from
// warm to white to red to a dim blue. `hour` is where it starts, so a scene can open at dusk.
Day_Cycle :: struct @Script {
    hour: float = 15; @range(0,24)
    day_seconds: float = 90; @range(5,600) // a full day, in real seconds
    noon: float = 3.2; @range(0,10) // brightness at midday
}

update :: (cycle: *Day_Cycle, entity: Entity, game: *Game, dt: float) {
    light := get(*game.world, entity, Light);
    if !light return;

    cycle.hour += dt * 24 / cycle.day_seconds;
    if cycle.hour >= 24 cycle.hour -= 24;

    // The sun is up from 6 to 18. `height` is 1 at noon and 0 on the horizon.
    angle := (cycle.hour - 6) / 12 * PI;
    height := sin(angle);

    transform(game, entity).rotation = facing(Vec3.{ -cos(angle) * 0.6, -max(height, 0.15), -0.4 });

    day := clamp(height * 3, 0, 1);
    warm := 1 - clamp(height * 2.5, 0, 1); // reddest near the horizon

    light.intensity = cycle.noon * day + 0.25;
    light.color = .{ 1, 0.95 - warm * 0.45, 0.9 - warm * 0.65, 1 };
    if day < 0.01 light.color = .{ 0.45, 0.55, 1, 1 };
}
