// A spinning coin picture. Its parent is a sensor body: the 2D world reports when something
// enters it, and the hero that did gets a point while the whole coin goes away. The picture is a
// child so that squashing it does not change the collider.
Coin :: struct @Script {
    spin: float = 3; @range(0,10) // turns per second, seen edge-on as a squash
    clock: float;
}

update :: (coin: *Coin, entity: Entity, game: *Game, dt: float) {
    coin.clock += dt;
    transform(game, entity).scale.x = abs(cos(coin.clock * coin.spin));

    sensor := parent_of(*game.world, entity);

    for collision_events_2d(game) {
        if it.kind != .SENSOR_BEGIN || it.a != sensor continue;

        hero := get(*game.world, it.b, Hero_2D);
        if !hero continue;

        hero.score += 1;
        despawn_tree(*game.world, sensor);

        // The score is shown by the entity named "Score".
        label := get(*game.world, find_named(game, "Score"), Text_Label);
        if label label.text = intern(tprint("Coins %", hero.score));

        return;
    }
}
