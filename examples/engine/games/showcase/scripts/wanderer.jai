// Sends a navigation agent to a random walkable point, waits a moment after it arrives and picks
// another. The agent walks the navigation mesh, steers around the others and around obstacles.
Wanderer :: struct @Script {
    pause: float = 1.5; @range(0,10) // seconds to rest after arriving
    rest: float;
}

update :: (wanderer: *Wanderer, entity: Entity, game: *Game, dt: float) {
    agent := get(*game.world, entity, Nav_Agent);
    if !agent return;

    if agent.has_destination && !has_arrived(game, entity) return;

    wanderer.rest += dt;
    if wanderer.rest < wanderer.pause return;

    wanderer.rest = 0;

    point, found := random_nav_point(game);
    if found set_destination(game, entity, point);
}
