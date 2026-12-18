// A player stand-in for the multiplayer lab: it runs round a circle by itself, and so the lab has
// something to replicate even with nobody connected. It runs on the server only; clients get its
// position from the snapshots (Net replicates `Transform` when it is told to).
Net_Bot :: struct @Script {
    radius: float = 5; @range(0,30)
    speed: float = 1.4; @range(0,10) // radians per second
    angle: float;
}

update :: (bot: *Net_Bot, entity: Entity, game: *Game, dt: float) {
    bot.angle += bot.speed * dt;
    transform(game, entity).position = Vec3.{ cos(bot.angle) * bot.radius, 0.5, sin(bot.angle) * bot.radius };
}
