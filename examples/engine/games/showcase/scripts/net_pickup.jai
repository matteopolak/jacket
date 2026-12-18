// A pickup whose state is replicated. `Pickup_State` is a component noted @Replicated, so the
// network sends it to every client that can see the entity, with nothing written by hand. The
// server decides who picks it up: when a Net_Bot comes close, `taken` goes up and the pickup jumps
// to the next spot on its ring. A client only ever sees the result.
Pickup_State :: struct @Script @Replicated {
    taken: s32; // how many times it was picked up
}

Net_Pickup :: struct @Script {
    reach: float = 0.9; @range(0.1,5)
    ring: float = 5; @range(1,30)
}

update :: (pickup: *Net_Pickup, entity: Entity, game: *Game, dt: float) {
    state := get(*game.world, entity, Pickup_State);
    if !state return;

    body := transform(game, entity);

    for view: query(*game.world, .[Net_Bot, Transform]) {
        for place: column(view, Transform) {
            if length_squared(place.position - body.position) > pickup.reach * pickup.reach continue;

            state.taken += 1;

            // The golden angle spreads the spots evenly round the ring.
            angle := cast(float) state.taken * 2.39996;

            body.position = Vec3.{ cos(angle) * pickup.ring, 0.5, sin(angle) * pickup.ring };

            return;
        }
    }
}
