// A spinning, bobbing pickup. When a player comes within `radius` it heals them, adds one to their
// score and moves to the next spot on a ring around the middle.
Pickup :: struct @Script {
    spin: float = 2; @range(-10,10) // turns, radians per second
    bob: float = 0.15; @range(0,2)
    heal: float = 25; @range(0,100)
    radius: float = 0.9; @range(0.1,5)
    ring: float = 4; @range(1,20) // how far from the middle it reappears
    height: float; // where it bobs around, from its position when play starts
    age: float;
    spot: s32;
}

start :: (pickup: *Pickup, entity: Entity, game: *Game) {
    pickup.height = transform(game, entity).position.y;
    pickup.age = 0;
}

update :: (pickup: *Pickup, entity: Entity, game: *Game, dt: float) {
    body := transform(game, entity);

    pickup.age += dt;
    body.rotation = quat_axis_angle(.{ 0, 1, 0 }, pickup.spin * dt) * body.rotation;
    body.position.y = pickup.height + sin(pickup.age * 3) * pickup.bob;

    for view: query(*game.world, .[Player, Health, Transform]) {
        players := column(view, Player);
        healths := column(view, Health);
        places := column(view, Transform);

        for *players {
            offset := places[it_index].position - body.position;
            offset.y = 0;
            if length_squared(offset) > pickup.radius * pickup.radius continue;

            heal(*healths[it_index], pickup.heal);
            it.score += 1;

            // The golden angle spreads the spots evenly around the ring.
            pickup.spot += 1;
            angle := cast(float) pickup.spot * 2.39996;

            body.position.x = cos(angle) * pickup.ring;
            body.position.z = sin(angle) * pickup.ring;

            return;
        }
    }
}
