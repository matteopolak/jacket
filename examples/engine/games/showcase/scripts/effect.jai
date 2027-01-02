// Gives the entity one of the engine's ready-made particle emitters. It runs in the scene view
// too (@EditMode), so the fire burns while you edit. Change `preset` to swap the look.
Effect :: struct @Script @EditMode {
    preset: Particle_Preset;
    seed: u32 = 1;
}

update :: (effect: *Effect, entity: Entity, game: *Game, dt: float) {
    if has(*game.world, entity, Particle_Emitter) return;

    emitter := particle_preset(effect.preset);
    emitter.seed = effect.seed;

    add(*game.world, entity, emitter);
}
