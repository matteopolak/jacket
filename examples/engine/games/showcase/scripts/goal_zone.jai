// A sensor volume that counts what falls into it. Sensors report TRIGGER_ENTER events instead of
// pushing anything; the count is written to the text label on the same entity.
Goal_Zone :: struct @Script {
    caught: s32;
    title: string = "Goal";
}

update :: (zone: *Goal_Zone, entity: Entity, game: *Game, dt: float) {
    changed := false;

    for collision_events(game) {
        if it.kind == .TRIGGER_ENTER && (it.a == entity || it.b == entity) {
            zone.caught += 1;
            changed = true;
        }
    }

    label := get(*game.world, entity, Text_Label);
    if label && (changed || !label.text.count) label.text = intern(tprint("% %", zone.title, zone.caught));
}
