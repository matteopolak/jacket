// Removes the entity after a while, so things that are shot or dropped do not pile up for ever.
Lifetime :: struct @Script {
    seconds: float = 8; @range(0.1,600)
}

update :: (life: *Lifetime, entity: Entity, game: *Game, dt: float) {
    life.seconds -= dt;
    if life.seconds <= 0 despawn(*game.world, entity);
}
