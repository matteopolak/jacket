// Shows the player's health and score in the entity's Text_Label.
Hud :: struct @Script {}

update :: (hud: *Hud, entity: Entity, game: *Game, dt: float) {
    label := get(*game.world, entity, Text_Label);
    if !label return;

    for view: query(*game.world, .[Player, Health]) {
        player := column(view, Player);
        health := column(view, Health);

        if !player.count continue;

        // Whole numbers only, so few distinct strings are interned.
        label.text = intern(tprint("Health %   Score %   (WASD to walk, Space to jump)", cast(s32) ceil(health[0].hp), player[0].score));

        return;
    }
}
