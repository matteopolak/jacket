// The mixer: voices, buses and the block renderer. No allocation after `init_mixer`.

// Everything that mixes: the voices, the buses and the listener.
Mixer :: struct {
    assets: *Assets;
    sample_rate: s32 = 48000;
    voices: [] Voice;
    buses: [MAX_BUSES] Audio_Bus;
    listener: Listener;
    doppler: float; @range(0,4) // 0: off
    speed_of_sound: float = 343;
    reverb_level: float = 1; @range(0,2)
    paused: bool; // renders silence and does not advance voices
    stats: Mixer_Stats;
    serial: u64;
    scratch: [] float32; // one stereo block per bus
    lowpass_state: [MAX_BUSES][2] float;
    reverb: Reverb;
}

// Sets a mixer up: `max_voices` voice slots, the `master`, `sfx` and `music` buses, the scratch
// blocks and the reverb. This is the only place the mixer allocates.
init_mixer :: (mixer: *Mixer, assets: *Assets, sample_rate: s32 = 48000, max_voices: s32 = 64) {
    mixer.* = .{};
    mixer.assets = assets;
    mixer.sample_rate = max(sample_rate, 1);
    mixer.voices = NewArray(max(max_voices, 1), Voice);
    mixer.scratch = NewArray(MAX_BUSES * MIX_BLOCK * 2, float32);

    mixer.buses[BUS_MASTER] = .{ name = "master", used = true };
    mixer.buses[BUS_SFX] = .{ name = "sfx", used = true };
    mixer.buses[BUS_MUSIC] = .{ name = "music", used = true };

    init_reverb(*mixer.reverb, mixer.sample_rate);
}

// Releases the mixer's memory.
free_mixer :: (mixer: *Mixer) {
    array_free(mixer.voices);
    array_free(mixer.scratch);
    free_reverb(*mixer.reverb);
    mixer.* = .{};
}

// The playing voice an id names, or null.
find_voice :: (mixer: *Mixer, id: Voice_Id) -> *Voice {
    if id.generation == 0 || id.index >= cast(u32) mixer.voices.count return null;

    voice := *mixer.voices[id.index];
    if !voice.active || voice.generation != id.generation return null;

    return voice;
}

// Takes a free voice slot, or the oldest voice's when none is free.
start_voice :: (mixer: *Mixer, options: Play_Options) -> Voice_Id {
    if !mixer.assets || !get(*mixer.assets.clips, options.clip) return .{};
    if mixer.voices.count == 0 return .{};

    slot := -1;
    oldest := -1;

    for *mixer.voices {
        if !it.active {
            slot = it_index;
            break;
        }

        if oldest < 0 || it.serial < mixer.voices[oldest].serial oldest = it_index;
    }

    if slot < 0 {
        slot = oldest;
        mixer.stats.voices_stolen += 1;
    }

    voice := *mixer.voices[slot];
    generation := voice.generation + 1;

    if generation == 0 generation = 1;

    mixer.serial += 1;
    voice.* = .{
        clip = options.clip, volume = max(options.volume, 0), pitch = clamp(options.pitch, 0.01, 16), looping = options.looping,
        bus = ifx options.bus >= 0 && options.bus < MAX_BUSES && mixer.buses[options.bus].used then options.bus else BUS_SFX,
        spatial = options.spatial, position = options.position, min_distance = options.min_distance,
        max_distance = options.max_distance, attenuation = options.attenuation, owner = options.owner,
        generation = generation, serial = mixer.serial, active = true
    };

    mixer.stats.voices_started += 1;

    return .{ cast(u32) slot, generation };
}

// Renders `frames` frames of sound into `out`, interleaved with `channels` channels (1: mono, 2:
// stereo; with more, the extra channels are silent). `out` is overwritten, not added to. The result
// depends only on the mixer's state, so the same calls give the same samples every time.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// source := Audio_Clip.{ channels = 1, sample_rate = 4 };
// for 1..2 array_add(*source.samples, 1.0, -1.0);
// clip := add_clip(*assets, source);
// mixer: Mixer;
// init_mixer(*mixer, *assets, 4, 2);
// defer free_mixer(*mixer);
// play_sound(*mixer, clip);
// out: [8] float;
// mix(*mixer, out, 4, 2);
// assert(out[0] == 1 && out[2] == -1 && out[6] == -1);
// ```
mix :: (mixer: *Mixer, out: [] float32, frames: s64, channels: s32) {
    assert(channels >= 1 && out.count >= frames * channels, "mix: the output buffer is too small");

    memset(out.data, 0, frames * channels * size_of(float32));
    if mixer.paused || frames <= 0 return;

    done := 0;
    while done < frames {
        count := min(cast(s64) MIX_BLOCK, frames - done);
        mix_block(mixer, out.data + done * channels, count, channels);
        done += count;
    }

    mixer.stats.frames_mixed += frames;
}

#scope_file

// One block of at most MIX_BLOCK frames: voices into their buses, buses into the master bus.
mix_block :: (mixer: *Mixer, out: *float32, frames: s64, channels: s32) {
    stride := MIX_BLOCK * 2;
    clear := frames * 2 * size_of(float32);

    for bus: 0..MAX_BUSES - 1 if mixer.buses[bus].used memset(mixer.scratch.data + bus * stride, 0, clear);

    for *mixer.voices {
        if !it.active continue;
        mix_voice(mixer, it, mixer.scratch.data + it.bus * stride, frames);
    }

    master := mixer.scratch.data + BUS_MASTER * stride;
    send_total := 0.0;

    // Other buses: filter, scale, add to the master bus, and note what goes to the reverb.
    for bus: 1..MAX_BUSES - 1 {
        settings := mixer.buses[bus];
        if !settings.used continue;

        block := mixer.scratch.data + bus * stride;

        apply_bus(mixer, bus, block, frames);
        send_total += settings.reverb_send;

        for i: 0..frames * 2 - 1 master[i] += block[i] * settings.volume;
    }

    // The reverb hears each bus by its send; its output joins the master bus.
    if send_total > 0 {
        run_reverb(mixer, master, frames, mixer.reverb_level);
    }

    apply_bus(mixer, BUS_MASTER, master, frames);
    gain := mixer.buses[BUS_MASTER].volume * mixer.listener.gain;

    for f: 0..frames - 1 {
        l := master[f * 2] * gain;
        r := master[f * 2 + 1] * gain;

        if channels == 1 {
            out[f] = (l + r) * 0.5;
        } else {
            out[f * channels] = l;
            out[f * channels + 1] = r;
        }
    }
}

// The one-pole low-pass of a bus, if it has one. The coefficient is a rational function of the
// cutoff, so it is the same everywhere (no exp or sin).
apply_bus :: (mixer: *Mixer, bus: s64, block: *float32, frames: s64) {
    hz := mixer.buses[bus].lowpass_hz;
    if hz <= 0 return;

    w := TAU * hz / cast(float) mixer.sample_rate;
    a := w / (1 + w);

    for channel: 0..1 {
        y := mixer.lowpass_state[bus][channel];

        for f: 0..frames - 1 {
            y += a * (block[f * 2 + channel] - y);
            block[f * 2 + channel] = y;
        }

        mixer.lowpass_state[bus][channel] = y;
    }
}

// How loud a 3D voice is at a distance.
attenuation_gain :: (voice: *Voice, distance: float) -> float {
    if distance <= voice.min_distance return 1;
    if distance >= voice.max_distance return 0;

    if voice.attenuation == .INVERSE return voice.min_distance / distance;

    return 1 - (distance - voice.min_distance) / (voice.max_distance - voice.min_distance);
}

// The left and right gain of a voice for this block.
voice_gains :: (mixer: *Mixer, voice: *Voice) -> float, float {
    if !voice.spatial return voice.volume, voice.volume;

    offset := voice.position - mixer.listener.position;
    distance := length(offset);
    gain := voice.volume * attenuation_gain(voice, distance);

    // Balance by the source's side: the near ear stays at full gain, the far one falls off.
    pan := 0.0;

    if distance > 0.0001 pan = clamp(dot(offset, mixer.listener.right) / distance, -1, 1);

    return gain * min(1.0, 1 - pan), gain * min(1.0, 1 + pan);
}

// Adds one voice's next `frames` frames into a bus block.
mix_voice :: (mixer: *Mixer, voice: *Voice, block: *float32, frames: s64) {
    clip := get(*mixer.assets.clips, voice.clip);

    if !clip || clip.channels < 1 || clip.samples.count < clip.channels {
        voice.active = false;
        return;
    }

    mixer.stats.voices_mixed += 1;

    channels := cast(s64) clip.channels;
    clip_frames := cast(s64) (clip.samples.count / clip.channels);
    samples := clip.samples.data;

    pitch := voice.pitch;

    if mixer.doppler > 0 && voice.spatial {
        // The listener and the source move along the line between them; a source coming closer sounds higher.
        offset := voice.position - mixer.listener.position;
        distance := length(offset);

        if distance > 0.0001 {
            direction := offset * (1 / distance);
            approach_listener := dot(mixer.listener.velocity, direction);
            approach_source := dot(voice.velocity, direction);
            speed := mixer.speed_of_sound;
            shift := (speed + approach_listener * mixer.doppler) / max(speed + approach_source * mixer.doppler, 1);

            voice.doppler_pitch = clamp(shift, 0.5, 2);
        }

        pitch *= voice.doppler_pitch;
    }

    step := cast(float64) pitch * cast(float64) clip.sample_rate / cast(float64) mixer.sample_rate;
    target_left, target_right := voice_gains(mixer, voice);

    if !voice.ramped {
        voice.gain_left = target_left;
        voice.gain_right = target_right;
        voice.ramped = true;
    }

    // Gains move in a straight line over the block, so moving sources do not click.
    gain_left := voice.gain_left;
    gain_right := voice.gain_right;
    delta_left := (target_left - gain_left) / cast(float) frames;
    delta_right := (target_right - gain_right) / cast(float) frames;

    cursor := voice.cursor;
    stereo := channels >= 2;
    looping := voice.looping;
    finished := false;

    for f: 0..frames - 1 {
        index := cast(s64) cursor;
        fraction := cast(float) (cursor - cast(float64) index);
        next := index + 1;

        if next >= clip_frames {
            if looping next = 0;
            else next = index;
        }

        left0 := samples[index * channels];
        left1 := samples[next * channels];
        left := left0 + (left1 - left0) * fraction;
        right := left;

        if stereo {
            right0 := samples[index * channels + 1];
            right1 := samples[next * channels + 1];
            right = right0 + (right1 - right0) * fraction;
        }

        gain_left += delta_left;
        gain_right += delta_right;
        block[f * 2] += left * gain_left;
        block[f * 2 + 1] += right * gain_right;

        cursor += step;

        if cursor >= cast(float64) clip_frames {
            if looping {
                while cursor >= cast(float64) clip_frames cursor -= cast(float64) clip_frames;
            } else {
                finished = true;
                break;
            }
        }
    }

    voice.cursor = cursor;
    voice.gain_left = target_left;
    voice.gain_right = target_right;

    if finished {
        voice.active = false;
        mixer.stats.voices_finished += 1;
    }
}
