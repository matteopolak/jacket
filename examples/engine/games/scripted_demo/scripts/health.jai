// Health that drains over time, so the player has to keep collecting pickups. At zero the player
// starts over at `respawn` with a score of zero.
Health :: struct @Script {
    hp: float = 100; @range(0,100)
    max_hp: float = 100; @range(1,1000)
    drain: float = 4; @range(0,50) // lost per second
    respawn: Vec3 = .{ 0, 0.5, 0 };
}

update :: (health: *Health, entity: Entity, game: *Game, dt: float) {
    health.hp = max(health.hp - health.drain * dt, 0);
    if health.hp > 0 return;

    log("Out of health: starting over");
    health.hp = health.max_hp;
    transform(game, entity).position = health.respawn;

    player := get(*game.world, entity, Player);
    if player player.score = 0;
}

// Adds `amount`, up to `max_hp`.
heal :: (health: *Health, amount: float) {
    health.hp = min(health.hp + amount, health.max_hp);
}
