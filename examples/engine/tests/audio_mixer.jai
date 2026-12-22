#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
AudioOut :: #import "Extensions/Audio";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

AUDIO_RATE :: 8000;

// A mixer with its own assets, for tests that do not need a game.
Audio_Rig :: struct {
    assets: Assets;
    mixer: Mixer;
}

audio_rig :: (rig: *Audio_Rig, voices: s32 = 16) {
    init_mixer(*rig.mixer, *rig.assets, AUDIO_RATE, voices);
}

audio_rig_free :: (rig: *Audio_Rig) {
    free_mixer(*rig.mixer);
    free(*rig.assets);
}

// A sine of `amplitude` with 16 samples per cycle, `frames` long, as a mono clip.
audio_tone :: (rig: *Audio_Rig, amplitude: float, frames: s64 = AUDIO_RATE, rate: s32 = AUDIO_RATE) -> Audio_Handle {
    clip := Audio_Clip.{ channels = 1, sample_rate = rate };
    for 0..frames - 1 array_add(*clip.samples, amplitude * dsin(cast(float) it * TAU / 16));
    return add_clip(*rig.assets, clip);
}

// A clip that holds one value, to read gains straight from the output.
audio_constant :: (rig: *Audio_Rig, value: float, frames: s64) -> Audio_Handle {
    clip := Audio_Clip.{ channels = 1, sample_rate = AUDIO_RATE };
    for 0..frames - 1 array_add(*clip.samples, value);
    return add_clip(*rig.assets, clip);
}

// A clip with these samples.
audio_literal :: (rig: *Audio_Rig, channels: s32, values: [] float32) -> Audio_Handle {
    clip := Audio_Clip.{ channels = channels, sample_rate = AUDIO_RATE };
    for values array_add(*clip.samples, it);
    return add_clip(*rig.assets, clip);
}

audio_render :: (rig: *Audio_Rig, frames: s64) -> [] float32 {
    out := NewArray(frames * 2, float32,, temp);
    mix(*rig.mixer, out, frames, 2);
    return out;
}

// Frames `first` to `first + count - 1` of an interleaved stereo buffer.
audio_frames :: (items: [] float32, first: s64, count: s64) -> [] float32 {
    return array_view(items, first * 2, count * 2);
}

audio_stats_of :: (out: [] float32, channel: s64) -> peak: float, rms: float {
    peak := 0.0;
    sum := 0.0;
    frames := out.count / 2;

    for f: 0..frames - 1 {
        v := out[f * 2 + channel];
        peak = max(peak, abs(v));
        sum += v * v;
    }

    return peak, sqrt(sum / cast(float) frames);
}

audio_tone_has_expected_peak_and_rms :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);
    clip := audio_tone(*rig, 0.5, 4000);

    play_sound(*rig.mixer, clip);
    out := audio_render(*rig, 4000);
    left_peak, left_rms := audio_stats_of(out, 0);
    right_peak, right_rms := audio_stats_of(out, 1);

    assert(approx_equal(left_peak, 0.5, 0.0001) && approx_equal(left_rms, 0.5 / sqrt(2.0), 0.001));
    assert(left_peak == right_peak && left_rms == right_rms);
    assert(voice_count(*rig.mixer) == 0);

    // Volume, bus and master volumes multiply.
    play_sound(*rig.mixer, clip, volume = 0.5);
    set_bus_volume(*rig.mixer, "sfx", 0.5);
    set_master_volume(*rig.mixer, 0.5);
    out = audio_render(*rig, 4000);
    _, rms := audio_stats_of(out, 0);

    assert(approx_equal(rms, 0.5 / sqrt(2.0) * 0.125, 0.001));
    assert(rig.mixer.stats.voices_started == 2 && rig.mixer.stats.frames_mixed == 8000);

    // A listener gain scales everything (that is what Audio_Listener.gain is).
    rig.mixer.listener.gain = 2;
    play_sound(*rig.mixer, clip, volume = 0.5);
    out = audio_render(*rig, 4000);
    _, rms = audio_stats_of(out, 0);
    assert(approx_equal(rms, 0.5 / sqrt(2.0) * 0.25, 0.001));

    // Mono output averages the channels.
    rig.mixer.listener.gain = 1;
    set_master_volume(*rig.mixer, 1);
    set_bus_volume(*rig.mixer, "sfx", 1);
    play_sound(*rig.mixer, clip);
    mono := NewArray(16, float32,, temp);

    mix(*rig.mixer, mono, 16, 1);
    assert(approx_equal(mono[4], 0.5, 0.0001) && approx_equal(mono[12], -0.5, 0.0001));

    // Output channels beyond the second stay silent.
    quad := NewArray(16, float32,, temp);

    play_sound(*rig.mixer, clip);
    mix(*rig.mixer, quad, 4, 4);
    assert(approx_equal(quad[4 * 1 + 0], quad[4 * 1 + 1], 0.0001) && quad[2] == 0 && quad[3] == 0 && quad[6] == 0);
} @test

audio_pitch_scales_duration_and_interpolates :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);
    clip := audio_constant(*rig, 0.25, 8000);

    // Pitch 1: ends after exactly the clip's frames; pitch 2: half; pitch 0.5: twice.
    one := play_sound(*rig.mixer, clip);
    two := play_sound(*rig.mixer, clip, pitch = 2);
    half := play_sound(*rig.mixer, clip, pitch = 0.5);

    audio_render(*rig, 3999);
    assert(is_playing(*rig.mixer, one) && is_playing(*rig.mixer, two) && is_playing(*rig.mixer, half));
    audio_render(*rig, 1);
    assert(is_playing(*rig.mixer, one) && !is_playing(*rig.mixer, two) && is_playing(*rig.mixer, half));
    audio_render(*rig, 4000);
    assert(!is_playing(*rig.mixer, one) && is_playing(*rig.mixer, half));
    audio_render(*rig, 8000);
    assert(!is_playing(*rig.mixer, half) && voice_count(*rig.mixer) == 0 && rig.mixer.stats.voices_finished == 3);

    // A clip recorded at a different rate is resampled to the mixer's: 4 kHz at 8 kHz takes twice as long.
    slow := audio_constant(*rig, 1, 4000);
    get(*rig.assets.clips, slow).sample_rate = 4000;
    voice := play_sound(*rig.mixer, slow);

    audio_render(*rig, 7999);
    assert(is_playing(*rig.mixer, voice));
    audio_render(*rig, 1);
    assert(!is_playing(*rig.mixer, voice));

    // Between samples the output is the straight line between them.
    ramp := audio_literal(*rig, 1, .[0, 1, 2, 3, 4, 5, 6, 7]);

    play_sound(*rig.mixer, ramp, pitch = 0.5);
    out := audio_render(*rig, 6);
    for expected: float.[0, 0.5, 1, 1.5, 2, 2.5] assert(approx_equal(out[it_index * 2], expected, 0.0001));

    // Stereo clips keep their channels apart.
    stereo := audio_literal(*rig, 2, .[1, -1, 1, -1]);

    stop_all(*rig.mixer);
    play_sound(*rig.mixer, stereo);
    out = audio_render(*rig, 2);
    assert(out[0] == 1 && out[1] == -1 && out[2] == 1 && out[3] == -1);
} @test

audio_looping_wraps_without_a_gap :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);

    clip := audio_tone(*rig, 0.8, 100);
    voice := play(*rig.mixer, .{ clip = clip, looping = true });
    out := audio_render(*rig, 1000);

    assert(is_playing(*rig.mixer, voice) && rig.mixer.stats.voices_finished == 0);
    for 0..899 assert(out[it * 2] == out[(it + 100) * 2]);

    // Pitched loops keep playing across the wrap.
    stop(*rig.mixer, voice);
    assert(!is_playing(*rig.mixer, voice));
    pitched := play(*rig.mixer, .{ clip = clip, looping = true, pitch = 1.5 });

    audio_render(*rig, 5000);
    assert(is_playing(*rig.mixer, pitched));

    // Without looping the sound ends, and then the mixer is silent.
    stop(*rig.mixer, pitched);
    play_sound(*rig.mixer, clip);
    out = audio_render(*rig, 200);
    _, rms := audio_stats_of(audio_frames(out, 100, 100), 0);

    assert(rms == 0 && voice_count(*rig.mixer) == 0);
} @test

audio_pans_by_the_listeners_orientation :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);
    clip := audio_tone(*rig, 0.5, 800);

    side :: (rig: *Audio_Rig, clip: Audio_Handle, position: Vec3) -> left: float, right: float {
        play_sound(*rig.mixer, clip, position = *position);
        out := audio_render(rig, 800);
        _, l := audio_stats_of(out, 0);
        _, r := audio_stats_of(out, 1);

        stop_all(*rig.mixer);

        return l, r;
    }

    // The listener at the origin looks down -z; its right is +x.
    left, right := side(*rig, clip, Vec3.{ 5, 0, 0 });

    assert(left == 0 && right > 0.2);
    left, right = side(*rig, clip, Vec3.{ -5, 0, 0 });
    assert(right == 0 && left > 0.2);
    left, right = side(*rig, clip, Vec3.{ 0, 0, -5 });
    assert(left == right && left > 0.2);
    left, right = side(*rig, clip, Vec3.{ 0, 3, 0 }); // straight above: no side
    assert(left == right && left > 0.2);

    // Between ahead and the side: the near ear is louder, the far one is not silent.
    left, right = side(*rig, clip, Vec3.{ 2, 0, -2 });
    assert(right > left && left > 0);

    // Turn the listener around: the same source is on the other side.
    set_listener(*rig.mixer, Vec3.{ 0, 0, 0 }, forward = Vec3.{ 0, 0, 1 }, right = Vec3.{ -1, 0, 0 });
    left, right = side(*rig, clip, Vec3.{ 5, 0, 0 });
    assert(right == 0 && left > 0.2);
} @test

audio_distance_attenuates_between_min_and_max :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);
    clip := audio_constant(*rig, 1, 100);

    gain_at :: (rig: *Audio_Rig, clip: Audio_Handle, distance: float, kind: Attenuation) -> float {
        play(*rig.mixer, .{ clip = clip, spatial = true, position = rig.mixer.listener.position + Vec3.{ 0, 0, -distance },
                            min_distance = 2, max_distance = 10, attenuation = kind });
        out := audio_render(rig, 4);

        stop_all(*rig.mixer);
        assert(out[0] == out[1]); // straight ahead: both ears

        return out[0];
    }

    // Linear: full inside min, straight down to zero at max.
    assert(gain_at(*rig, clip, 0.5, .LINEAR) == 1);
    assert(gain_at(*rig, clip, 2, .LINEAR) == 1);
    assert(approx_equal(gain_at(*rig, clip, 6, .LINEAR), 0.5, 0.0001));
    assert(approx_equal(gain_at(*rig, clip, 8, .LINEAR), 0.25, 0.0001));
    assert(gain_at(*rig, clip, 10, .LINEAR) == 0);
    assert(gain_at(*rig, clip, 50, .LINEAR) == 0);

    // Inverse: min / distance.
    assert(approx_equal(gain_at(*rig, clip, 4, .INVERSE), 0.5, 0.0001));
    assert(approx_equal(gain_at(*rig, clip, 8, .INVERSE), 0.25, 0.0001));
    assert(gain_at(*rig, clip, 12, .INVERSE) == 0);

    // Distance is measured from the listener, wherever it is.
    set_listener(*rig.mixer, Vec3.{ 100, 0, 0 }, forward = Vec3.{ 0, 0, -1 }, right = Vec3.{ 1, 0, 0 });
    assert(approx_equal(gain_at(*rig, clip, 6, .LINEAR), 0.5, 0.0001));

    // Sounds without a position ignore all of it.
    play_sound(*rig.mixer, clip);
    out := audio_render(*rig, 2);

    assert(out[0] == 1 && out[1] == 1);
} @test

audio_buses_filter_and_reverb :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);

    // The nyquist tone (+1, -1, ...) is what a low-pass takes away; a constant passes.
    clip := Audio_Clip.{ channels = 1, sample_rate = AUDIO_RATE };
    for 0..1999 array_add(*clip.samples, ifx it % 2 == 0 then 1.0 else -1.0);

    nyquist := add_clip(*rig.assets, clip);
    steady := audio_constant(*rig, 1, 2000);

    assert(find_bus(*rig.mixer, "music") == BUS_MUSIC && find_bus(*rig.mixer, "nope") == -1);
    play(*rig.mixer, .{ clip = nyquist, bus = BUS_MUSIC });
    out := audio_render(*rig, 1000);
    peak, _ := audio_stats_of(out, 0);

    assert(peak == 1);

    stop_all(*rig.mixer);
    set_bus_lowpass(*rig.mixer, "music", 300);
    play(*rig.mixer, .{ clip = nyquist, bus = BUS_MUSIC });
    out = audio_render(*rig, 1000);
    peak, _ = audio_stats_of(out, 0);
    assert(peak < 0.3);

    stop_all(*rig.mixer);
    play(*rig.mixer, .{ clip = steady, bus = BUS_MUSIC });
    out = audio_render(*rig, 1000);
    assert(approx_equal(out[1998], 1, 0.001) && out[2] < 1); // settles to 1, from below

    // New buses can be added, up to a limit.
    ui := add_bus(*rig.mixer, "ui");

    assert(ui >= 3 && add_bus(*rig.mixer, "ui") == ui);
    assert(set_bus_volume(*rig.mixer, "ui", 0.5));
    for 1..MAX_BUSES add_bus(*rig.mixer, tprint("extra%", it));

    assert(add_bus(*rig.mixer, "one more") == -1);

    // Reverb: with a send, sound keeps ringing after the clip ends and then fades; without one it stops dead.
    stop_all(*rig.mixer);
    short := audio_constant(*rig, 0.5, 100);

    play(*rig.mixer, .{ clip = short });
    out = audio_render(*rig, 3000);
    dry_tail, _ := audio_stats_of(audio_frames(out, 1000, 2000), 0); // the music low-pass has long settled

    assert(dry_tail < 0.000001);

    set_bus_reverb(*rig.mixer, "sfx", 1);
    play(*rig.mixer, .{ clip = short });
    out = audio_render(*rig, 3000);
    early, _ := audio_stats_of(audio_frames(out, 200, 1000), 0);
    late, _ := audio_stats_of(audio_frames(out, 2000, 1000), 0);

    assert(early > 0.001 && late > 0 && late < early);
    out = audio_render(*rig, 40000);
    last, _ := audio_stats_of(audio_frames(out, 39000, 1000), 0);

    assert(last < early * 0.1);
} @test

audio_voices_are_reused_oldest_first :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig, 2);
    defer audio_rig_free(*rig);
    clip := audio_constant(*rig, 1, 1000);

    a := play_sound(*rig.mixer, clip);
    b := play_sound(*rig.mixer, clip);

    assert(voice_count(*rig.mixer) == 2);
    c := play_sound(*rig.mixer, clip); // no room: the oldest goes

    assert(rig.mixer.stats.voices_stolen == 1 && !is_playing(*rig.mixer, a) && is_playing(*rig.mixer, b) && is_playing(*rig.mixer, c));

    // Stale ids do nothing, even though the slot is in use again.
    set_volume(*rig.mixer, a, 0);
    stop(*rig.mixer, a);
    assert(is_playing(*rig.mixer, c) && c.index == a.index && c.generation != a.generation);

    // Volume changes reach a playing voice.
    set_volume(*rig.mixer, b, 0.25);
    stop(*rig.mixer, c);
    out := audio_render(*rig, 4);

    assert(out[0] == 0.25);

    // A clip that is not loaded plays nothing.
    assert(play(*rig.mixer, .{}).generation == 0);
    assert(play_sound(*rig.mixer, Audio_Handle.{ 7, 7 }).generation == 0);
} @test

audio_mixing_is_deterministic_and_allocation_free :: (t: *Test) {
    first: [4000] float32;
    second: [4000] float32;
    pieces: [4000] float32;

    for run: 0..2 {
        rig: Audio_Rig;

        audio_rig(*rig);
        defer audio_rig_free(*rig);
        clip := audio_tone(*rig, 0.3, 4000);
        looped := audio_tone(*rig, 0.2, 2000, 4000);

        set_bus_lowpass(*rig.mixer, "sfx", 1200);
        set_bus_reverb(*rig.mixer, "sfx", 0.3);
        rig.mixer.doppler = 1;
        at := Vec3.{ 3, 0, -4 };

        play_sound(*rig.mixer, clip, pitch = 1.3, position = *at);
        play(*rig.mixer, .{ clip = looped, looping = true, pitch = 0.7, volume = 0.5 });
        play(*rig.mixer, .{ clip = clip, bus = BUS_MUSIC, spatial = true, position = Vec3.{ -6, 1, 1 }, attenuation = .INVERSE });

        // Everything is allocated by now; mixing must not touch the heap.
        counting: Counting_Allocator;
        counting.backing = context.allocator;
        target: [] float32;
        if run == 0 target = first;
        if run == 1 target = second;
        if run == 2 target = pieces;

        {
            push_allocator(as_allocator(*counting));

            if run == 2 {
                // The same sound rendered in odd-sized pieces, crossing block boundaries.
                done := 0;
                sizes := s64.[1, 7, 100, 511, 512, 513, 250];
                n := 0;

                while done < 2000 {
                    count := min(sizes[n % sizes.count], 2000 - done);
                    mix(*rig.mixer, array_view(target, done * 2, count * 2), count, 2);
                    done += count;
                    n += 1;
                }
            } else {
                mix(*rig.mixer, target, 2000, 2);
            }
        }

        assert(counting.counters.allocations == 0);
        assert(rig.mixer.stats.frames_mixed == 2000 && rig.mixer.stats.voices_mixed >= 3);
    }

    // Two runs give the same bits; so does slicing the work differently (the gains of static
    // voices do not depend on block size).
    for 0..3999 assert(first[it] == second[it]);
    for 0..3999 assert(first[it] == pieces[it]);

    peak := 0.0;
    for first peak = max(peak, abs(it));

    assert(peak > 0.1);
} @test

audio_doppler_is_off_unless_asked :: (t: *Test) {
    rig: Audio_Rig;

    audio_rig(*rig);
    defer audio_rig_free(*rig);
    clip := audio_tone(*rig, 0.5, 8000);

    voice := play(*rig.mixer, .{ clip = clip, spatial = true, position = Vec3.{ 0, 0, -100 }, max_distance = 1000 });

    set_position(*rig.mixer, voice, Vec3.{ 0, 0, -90 }, dt = 0.1); // coming at 100 units a second
    audio_render(*rig, 64);
    assert(find_voice(*rig.mixer, voice).doppler_pitch == 1);

    rig.mixer.doppler = 1;
    audio_render(*rig, 64);
    approaching := find_voice(*rig.mixer, voice).doppler_pitch;

    assert(approaching > 1.3 && approaching < 1.5); // 343 / (343 - 100)

    set_position(*rig.mixer, voice, Vec3.{ 0, 0, -100 }, dt = 0.1); // now moving away
    audio_render(*rig, 64);
    assert(find_voice(*rig.mixer, voice).doppler_pitch < 1);
} @test

// --- With a game ---

audio_headless_game :: () -> *Game {
    return create_game(.{ window = false, threads = 0 });
}

audio_game_clip :: (game: *Game, value: float, frames: s64) -> Audio_Handle {
    clip := Audio_Clip.{ channels = 1, sample_rate = 48000 };
    for 0..frames - 1 array_add(*clip.samples, value);
    return add_clip(*game.assets, clip);
}

audio_sources_play_on_start_and_follow_entities :: (t: *Test) {
    game := audio_headless_game();

    defer destroy_game(game);
    world := *game.world;

    enable_audio(game);
    clip := audio_game_clip(game, 1, 48000 * 10);

    listener := spawn_with(world, Transform.{}, Audio_Listener.{ gain = 1 });
    source := spawn_with(world, Transform.{ position = Vec3.{ 5, 0, 0 } }, Audio_Source.{ clip = clip, min_distance = 1, max_distance = 20, looping = true });
    quiet := spawn_with(world, Transform.{}, Audio_Source.{ clip = clip, play_on_start = false });

    tick(game, 1.0 / 60);

    mixer := audio_mixer(game);

    assert(get(world, source, Audio_Source).voice >= 0 && get(world, quiet, Audio_Source).voice == -1);
    voice := mixer.voices[get(world, source, Audio_Source).voice];

    assert(voice.active && voice.owner == source && voice.spatial && voice.looping);
    assert(approx_equal(voice.position, Vec3.{ 5, 0, 0 }, 0.0001) && voice_count(mixer) == 1);

    // The voice follows its entity, and the listener follows its entity (position and orientation).
    get(world, source, Transform).position = Vec3.{ 0, 2, -3 };
    get(world, listener, Transform).position = Vec3.{ 10, 0, 0 };
    get(world, listener, Transform).rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, PI / 2);
    get(world, source, Audio_Source).volume = 0.5;
    tick(game, 1.0 / 60);
    voice = mixer.voices[get(world, source, Audio_Source).voice];
    assert(approx_equal(voice.position, Vec3.{ 0, 2, -3 }, 0.0001) && voice.volume == 0.5);
    assert(approx_equal(mixer.listener.position, Vec3.{ 10, 0, 0 }, 0.0001));
    assert(approx_equal(mixer.listener.right, get(world, listener, Transform).rotation * Vec3.{ 1, 0, 0 }, 0.0001) && !approx_equal(mixer.listener.right, Vec3.{ 1, 0, 0 }, 0.0001));
    assert(approx_equal(mixer.listener.forward, get(world, listener, Transform).rotation * Vec3.{ 0, 0, -1 }, 0.0001));

    // Gain on the listener reaches the mix.
    get(world, listener, Audio_Listener).gain = 0.5;
    tick(game, 1.0 / 60);
    assert(mixer.listener.gain == 0.5);

    // Despawning the entity stops its sound.
    despawn(world, source);
    tick(game, 1.0 / 60);
    assert(voice_count(mixer) == 0);
} @test

audio_one_shot_sources_play_once :: (t: *Test) {
    game := audio_headless_game();

    defer destroy_game(game);
    world := *game.world;

    enable_audio(game);
    clip := audio_game_clip(game, 1, 500);
    source := spawn_with(world, Transform.{}, Audio_Source.{ clip = clip, spatial = false });

    tick(game, 1.0 / 60);
    assert(get(world, source, Audio_Source).voice >= 0 && voice_count(audio_mixer(game)) == 1);

    out: [2000] float32;

    mix(audio_mixer(game), out, 1000, 2);
    assert(out[0] == 1 && out[998] == 1 && out[1000] == 0);
    assert(voice_count(audio_mixer(game)) == 0);

    tick(game, 1.0 / 60);
    assert(get(world, source, Audio_Source).voice == -2);
    tick(game, 1.0 / 60);
    assert(voice_count(audio_mixer(game)) == 0 && audio_stats(game).voices_started == 1);

    // Setting `voice` back to -1 plays it again.
    get(world, source, Audio_Source).voice = -1;
    tick(game, 1.0 / 60);
    assert(voice_count(audio_mixer(game)) == 1 && audio_stats(game).voices_started == 2);

    // A paused game is silent and its sounds wait.
    game.state = .PAUSED;
    tick(game, 1.0 / 60);
    frames := audio_stats(game).frames_mixed;

    mix(audio_mixer(game), out, 100, 2);
    assert(out[0] == 0 && audio_stats(game).frames_mixed == frames && voice_count(audio_mixer(game)) == 1);
    game.state = .PLAYING;
    tick(game, 1.0 / 60);
    mix(audio_mixer(game), out, 100, 2);
    assert(out[0] == 1);
} @test

audio_game_creates_its_mixer_on_first_sound :: (t: *Test) {
    game := audio_headless_game();

    defer destroy_game(game);
    assert(find_service(game, "audio") == null);
    clip := audio_game_clip(game, 0.5, 4800);

    voice := play_sound(game, clip, volume = 0.5);

    assert(find_service(game, "audio") != null && is_playing(audio_mixer(game), voice));
    set_volume(game, voice, 1);
    assert(set_bus_volume(game, "sfx", 0.5) && !set_bus_volume(game, "bogus", 1));
    out: [8] float;

    mix(audio_mixer(game), out, 4, 2);
    assert(out[0] == 0.25);
    stop(game, voice);
    assert(voice_count(audio_mixer(game)) == 0);
} @test

// A sink that keeps what it is given.
Audio_Test_Sink :: struct {
    samples: [..] s16;
    paused: bool;
    closed: bool;
}

audio_test_sink :: (sink: *Audio_Test_Sink) -> Audio_Sink {
    result: Audio_Sink;
    result.data = sink;
    result.put = (data: *void, samples: [] s16) -> bool {
        sink := cast(*Audio_Test_Sink) data;
        for samples array_add(*sink.samples, it);
        return true;
    };

    result.queued = (data: *void) -> s64 {
        return (cast(*Audio_Test_Sink) data).samples.count / 2;
    };

    result.clear = (data: *void) {};
    result.pause = (data: *void, paused: bool) {
        (cast(*Audio_Test_Sink) data).paused = paused;
    };
    result.close = (data: *void) {
        (cast(*Audio_Test_Sink) data).closed = true;
    };

    return result;
}

audio_output_receives_the_mix :: (t: *Test) {
    sink: Audio_Test_Sink;

    defer array_free(sink.samples);

    {
        game := audio_headless_game();

        defer destroy_game(game);
        clip := audio_game_clip(game, 0.5, 48000);

        play(game, .{ clip = clip, looping = true, volume = 1 });
        attach_audio_sink(game, audio_test_sink(*sink));

        tick(game, 1.0 / 60);

        // The output keeps 50 ms (2400 frames at 48 kHz) in the sink, in 16-bit stereo.
        assert(sink.samples.count == 2400 * 2);
        for sink.samples assert(it == 16384);

        tick(game, 1.0 / 60);
        assert(sink.samples.count == 2400 * 2); // the sink did not drain
    }

    assert(sink.closed);
} @test

// The system's own output: the mix reaches the device and keeps flowing as it plays, and asking again
// keeps the open device. It needs an output device, so it runs under `--needs audio_device`; the test
// below covers a machine without one.
audio_game_plays_through_the_system_device :: (t: *Test) {
    game := audio_headless_game();

    defer destroy_game(game);
    clip := audio_game_clip(game, 0.1, 48000);

    play(game, .{ clip = clip, looping = true, volume = 1 });

    assert(attach_audio_device(game));

    // The output prefills 50 ms; mixing past that means the device is taking frames.
    for 0..1000 {
        tick(game, 1.0 / 60);
        if audio_stats(game).frames_mixed > 4800 break;

        sleep_milliseconds(2);
    }

    assert(audio_stats(game).frames_mixed > 4800);
    assert(attach_audio_device(game)); // asking again keeps the open device
} @test @needs(.AUDIO_DEVICE)

// A driver that finds no device: the game stays silent, keeps running, and ends cleanly.
audio_game_without_a_device_stays_silent :: (t: *Test) {
    saved := audio_device_driver;

    defer audio_device_driver = saved;

    audio_device_driver = .{
        open = (rate: s32, channels: s32, producer: AudioOut.Audio_Producer) -> (device: *void, output: *Audio_Output) {
            return null, null;
        },
        close = (device: *void) {},
    };

    game := audio_headless_game();

    defer destroy_game(game);
    play(game, .{ clip = audio_game_clip(game, 0.5, 4800), looping = true, volume = 1 });

    assert(!attach_audio_device(game));

    for 1..5 tick(game, 1.0 / 60);

    assert(audio_stats(game).frames_mixed == 0);
    assert(find_service(game, "audio") != null);
} @test

// The device the driver below hands out: it can be unplugged, and another is found once it is back.
Lost_Device :: struct {
    output: Audio_Output;
    present: bool = true;
    broken: bool; // opens, and then takes no sound
    opened: s64;
    closed: s64;
    frames: s64;
}

lost_device: Lost_Device;

lost_device_driver :: () -> Audio_Device_Driver {
    return .{
        open = (rate: s32, channels: s32, producer: AudioOut.Audio_Producer) -> (device: *void, output: *Audio_Output) {
            if !lost_device.present return null, null;

            sink: AudioOut.Audio_Sink;

            sink.put = (data: *void, samples: [] s16) -> bool {
                if !lost_device.present || lost_device.broken return false;

                lost_device.frames += samples.count / 2;
                return true;
            };

            sink.queued = (data: *void) -> s64 {
                return 0;
            };

            sink.clear = (data: *void) {};
            sink.pause = (data: *void, paused: bool) {};
            lost_device.output = AudioOut.make_output(sink, producer, rate, channels);
            lost_device.opened += 1;

            return *lost_device, *lost_device.output;
        },
        close = (device: *void) {
            AudioOut.close_output(*lost_device.output);
            lost_device.closed += 1;
        },
    };
}

// A device that goes away (unplugged, or the sound server restarted) is closed, and the game plays
// on the next one that opens, without being asked.
audio_reopens_a_device_that_went_away :: (t: *Test) {
    saved := audio_device_driver;

    defer audio_device_driver = saved;

    lost_device = .{};
    audio_device_driver = lost_device_driver();

    game := audio_headless_game();

    defer destroy_game(game);
    play(game, .{ clip = audio_game_clip(game, 0.5, 4800), looping = true, volume = 1 });
    assert(attach_audio_device(game));
    tick(game, 0.1);
    assert(lost_device.frames > 0);

    lost_device.present = false;
    for 1..50 tick(game, 0.1);

    assert(lost_device.closed == 1 && lost_device.opened == 1);

    // Back again: found within half a minute, the longest wait between looks.
    lost_device.present = true;
    heard := lost_device.frames;

    for 1..310 tick(game, 0.1);

    assert(lost_device.opened == 2);
    assert(lost_device.frames > heard);
} @test

// A device that opens and then takes no sound is looked for less and less often: opening one can hold the
// game up for seconds.
audio_waits_longer_for_a_device_that_does_not_play :: (t: *Test) {
    saved := audio_device_driver;

    defer audio_device_driver = saved;

    lost_device = .{ broken = true };
    audio_device_driver = lost_device_driver();
    game := audio_headless_game();

    defer destroy_game(game);
    play(game, .{ clip = audio_game_clip(game, 0.5, 4800), looping = true, volume = 1 });
    assert(attach_audio_device(game));

    // Looked for after 1, 2, 4, 8 and 16 seconds.
    for 1..400 tick(game, 0.1);

    assert(lost_device.opened > 2 && lost_device.opened <= 6);
    assert(lost_device.closed == lost_device.opened);

    // It works again: found within half a minute.
    lost_device.broken = false;

    for 1..310 tick(game, 0.1);

    assert(lost_device.frames > 0);
} @test
