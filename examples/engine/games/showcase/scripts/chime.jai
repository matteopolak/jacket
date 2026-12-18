// Rings when something lands on it: the pitch is `note` and the loudness follows how hard it was
// hit. The tone is made here (Extensions/Audio-free, just a sine with a decay) and played in 3D from
// the bar, so it pans and fades with the camera's distance.
Chime :: struct @Script {
    note: float = 440; @range(80,2000) // Hz
    clip: Audio_Handle; @transient
}

start :: (chime: *Chime, entity: Entity, game: *Game) {
    name := tprint("chime %", chime.note);
    chime.clip = find(*game.assets.clips, name);

    if !is_valid(chime.clip) chime.clip = add_clip(*game.assets, make_tone(chime.note, 1.2), name);
}

update :: (chime: *Chime, entity: Entity, game: *Game, dt: float) {
    for collision_events(game) {
        if it.kind != .BEGIN || (it.a != entity && it.b != entity) || it.impulse < 0.5 continue;

        at := world_position(*game.world, entity);
        play_sound(game, chime.clip, volume = clamp(it.impulse * 0.15, 0.1, 1), position = *at);
    }
}
