// Ambient sound made from nothing: three sine pads a fifth apart, each a clip that loops with no
// click, played on the music bus. The bus has a reverb send and a low-pass filter that opens as the
// camera rises. Each pad drifts around the listener, so the mix pans slowly in 3D.
Ambience :: struct @Script {
    root: float = 110; @range(40,440) // Hz
    volume: float = 0.25; @range(0,1)
    reverb: float = 0.5; @range(0,1)
    radius: float = 6; @range(0.5,30)
    pads: [3] Voice_Id; @transient
    angle: float; @transient
}

start :: (ambience: *Ambience, entity: Entity, game: *Game) {
    mixer := audio_mixer(game);

    // A fifth is 3:2, an octave 2:1.
    ratios := float.[1, 1.5, 2];

    for ratio, i: ratios {
        frequency := ambience.root * ratio;
        name := tprint("pad %", frequency);
        clip := find(*game.assets.clips, name);

        if !is_valid(clip) clip = add_clip(*game.assets, pad_clip(frequency), name);

        position := world_position(*game.world, entity);

        ambience.pads[i] = play(mixer, .{ clip = clip, volume = ambience.volume, looping = true, bus = BUS_MUSIC,
            spatial = true, position = position, min_distance = 2, max_distance = 40, owner = entity });
    }

    set_bus_reverb(mixer, "music", ambience.reverb);
}

update :: (ambience: *Ambience, entity: Entity, game: *Game, dt: float) {
    mixer := audio_mixer(game);
    if !mixer return;

    ambience.angle += dt * 0.3;
    centre := world_position(*game.world, entity);

    for *pad, i: ambience.pads {
        turn := ambience.angle + cast(float) i * 2 * PI / 3;
        set_position(mixer, pad.*, centre + Vec3.{ cos(turn), 0.5, sin(turn) } * ambience.radius, dt);
    }

    // Brighter the higher the camera is.
    set_bus_lowpass(mixer, "music", clamp(600 + centre.y * 400, 600, 8000));
}

#scope_file

// Four seconds of a sine with a slow beat from a second, slightly detuned one. Every frequency is
// rounded to whole cycles in four seconds, so the end meets the start.
pad_clip :: (frequency: float) -> Audio_Clip {
    clip: Audio_Clip;
    clip.channels = 1;
    clip.sample_rate = 48000;

    seconds :: 4.0;
    count := cast(s64) (seconds * cast(float) clip.sample_rate);
    cycles := round(frequency * seconds);
    beat := cycles + 1;

    array_resize(*clip.samples, count, initialize = false);

    for i: 0..count - 1 {
        t := cast(float) i / cast(float) count;
        clip.samples[i] = (sin(t * cycles * 2 * PI) + sin(t * beat * 2 * PI) * 0.6) * 0.3;
    }

    return clip;
}
