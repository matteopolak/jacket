// Plays a property animation: tracks of keys that write any numeric member of any component by
// name. This one pulses the light on its entity and swings its colour, looping forever. The same
// tracks can be made in the editor's timeline.
Light_Show :: struct @Script {
    period: float = 4; @range(0.5,30) // seconds per loop
    low: float = 0.5; @range(0,50)
    high: float = 8; @range(0,50)
}

start :: (show: *Light_Show, entity: Entity, game: *Game) {
    library := enable_animation(game);
    clip: Property_Clip;
    clip.looping = true;

    pulse := add_track(*clip, "Light.intensity");

    add_key(*pulse.curve, 0, show.low);
    add_key(*pulse.curve, show.period * 0.5, show.high, .BEZIER);
    add_key(*pulse.curve, show.period, show.low);
    smooth_curve(*pulse.curve);

    // Red falls as blue rises, then back.
    red := add_track(*clip, "Light.color.x");

    add_key(*red.curve, 0, 1);
    add_key(*red.curve, show.period * 0.5, 0.2);
    add_key(*red.curve, show.period, 1);

    blue := add_track(*clip, "Light.color.z");

    add_key(*blue.curve, 0, 0.2);
    add_key(*blue.curve, show.period * 0.5, 1);
    add_key(*blue.curve, show.period, 0.2);

    update_clip_duration(*clip);

    add(*game.world, entity, Property_Animator.{ clip = add_property_clip(library, clip) });
}
