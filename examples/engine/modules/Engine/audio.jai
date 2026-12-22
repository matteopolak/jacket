// Audio: a software mixer, 3D sound and the `Audio_Source` / `Audio_Listener` components.
//
// The mixer (`Mixer`) owns a fixed set of voices. A voice plays an `Audio_Clip` with a volume, a
// pitch (resampled with linear interpolation), looping and, if it has a position, distance
// attenuation and stereo panning from the listener. Voices play on buses: `master` (0), `sfx` and
// `music`, each with a volume, an optional low-pass filter and a reverb send. `mix` renders the
// result into a buffer. It is deterministic (plain float arithmetic, no clocks, no allocation), so
// tests and replays can check exact samples, and it runs the same natively and in wasm.
//
// A game gets its mixer from `enable_audio` (called for you by the first `play_sound(game, ...)`).
// The `audio` system, in POST_UPDATE, starts `Audio_Source`s that play on start, moves 3D voices to
// their entities' world positions, follows the `Audio_Listener` entity, and feeds the output
// device. A game with a window plays through the device driver a platform layer installs (`audio_device_driver`); a headless game
// has no device and renders only when something calls `mix`.
//
// ```jai,no_run
// shot := load_sound(*game.assets, "shot.wav");
// play_sound(game, shot); // plain
// play_sound(game, shot, volume = 0.5, pitch = 1.2); // quieter, higher
// at := Vec3.{ 4, 0, -2 };
// voice := play_sound(game, shot, position = *at); // 3D
// set_bus_volume(game, "music", 0.3);
// stop(game, voice);
// ```
//
// A game with a window plays through the system's audio device, or WebAudio in the browser
// (platform.jai). `attach_audio_device` does the same for a game without one, and `attach_audio_sink` takes
// any other `Audio_Sink`.

#load "audio/mixer.jai";
#load "audio/reverb.jai";
#load "audio/output.jai";

// How many buses a mixer has at most.
MAX_BUSES :: 8;

// The first buses every mixer has.
BUS_MASTER :: 0;
BUS_SFX :: 1;
BUS_MUSIC :: 2;

// Frames the mixer renders at a time.
MIX_BLOCK :: 512;

// How loudness falls with distance between `min_distance` (full volume) and `max_distance` (silent).
Attenuation :: enum u8 {
    LINEAR; // straight down to zero at max_distance
    INVERSE; // min_distance / distance, silent beyond max_distance
}

// A mixing group: sounds on a bus are summed, filtered, and added to the master bus.
Audio_Bus :: struct {
    name: string;
    volume: float = 1; @range(0,4)
    lowpass_hz: float; @range(0,20000) // 0: no filter
    reverb_send: float; @range(0,1) // how much of the bus goes through the reverb
    used: bool;
}

// Names a playing voice. The zero value names none; a stale id (its voice ended) is harmless.
Voice_Id :: struct {
    index: u32;
    generation: u32;
}

// Everything one `play` needs; `.{}` plays a clip once at normal volume on the sfx bus.
Play_Options :: struct {
    clip: Audio_Handle;
    volume: float = 1;
    pitch: float = 1;
    looping: bool;
    bus: s32 = BUS_SFX;
    spatial: bool; // positioned in the world
    position: Vec3;
    min_distance: float = 1;
    max_distance: float = 50;
    attenuation: Attenuation;
    owner: Entity; // the entity that owns the voice (its end is tracked, its death stops the sound)
}

// A playing sound.
Voice :: struct {
    clip: Audio_Handle;
    cursor: float64; // frames into the clip
    volume: float = 1;
    pitch: float = 1;
    doppler_pitch: float = 1;
    looping: bool;
    bus: s32;
    spatial: bool;
    position: Vec3;
    velocity: Vec3;
    min_distance: float = 1;
    max_distance: float = 50;
    attenuation: Attenuation;
    owner: Entity;
    generation: u32;
    serial: u64; // start order, to find the oldest voice
    gain_left: float;
    gain_right: float;
    ramped: bool; // gains are valid; the first block jumps to them
    active: bool;
}

// Where sound is heard from.
Listener :: struct {
    position: Vec3;
    right: Vec3 = .{ 1, 0, 0 };
    forward: Vec3 = .{ 0, 0, -1 };
    velocity: Vec3;
    gain: float = 1;
}

// Counters for tests and the profiler.
Mixer_Stats :: struct {
    frames_mixed: s64;
    voices_mixed: s64; // voice blocks rendered
    voices_started: s64;
    voices_finished: s64;
    voices_stolen: s64;
}

// How to build a mixer.
Audio_Options :: struct {
    sample_rate: s32 = 48000;
    max_voices: s32 = 64;
    channels: s32 = 2; // of the output device
}

// Starts a sound with every option, or returns the zero `Voice_Id` if the clip is not loaded.
// When all voices are busy the oldest one is stopped to make room.
play :: (mixer: *Mixer, options: Play_Options) -> Voice_Id {
    return start_voice(mixer, options);
}

// Plays a clip: `volume` scales it, `pitch` speeds it up (2 is an octave higher and half as long),
// `position` (if given) makes it a 3D sound.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// source := Audio_Clip.{ channels = 1, sample_rate = 8000 };
// for 1..4 array_add(*source.samples, 0.5);
// clip := add_clip(*assets, source);
// mixer: Mixer;
// init_mixer(*mixer, *assets, 8000, 4);
// defer free_mixer(*mixer);
// voice := play_sound(*mixer, clip, volume = 0.5);
// assert(is_playing(*mixer, voice));
// out: [8] float;
// mix(*mixer, out, 4, 2);
// assert(out[0] == 0.25 && out[1] == 0.25);
// ```
play_sound :: (mixer: *Mixer, clip: Audio_Handle, volume: float = 1, pitch: float = 1, position: *Vec3 = null) -> Voice_Id {
    options := Play_Options.{ clip = clip, volume = volume, pitch = pitch };

    if position {
        options.spatial = true;
        options.position = position.*;
    }

    return start_voice(mixer, options);
}

// `play_sound` on a game's mixer, which is created on first use.
play_sound :: (game: *Game, clip: Audio_Handle, volume: float = 1, pitch: float = 1, position: *Vec3 = null) -> Voice_Id {
    return play_sound(audio_mixer(game), clip, volume, pitch, position);
}

// `play` on a game's mixer.
play :: (game: *Game, options: Play_Options) -> Voice_Id {
    return start_voice(audio_mixer(game), options);
}

// Stops a voice. A stale id does nothing.
stop :: (mixer: *Mixer, voice: Voice_Id) {
    v := find_voice(mixer, voice);
    if v v.active = false;
}

// `stop` on a game's mixer.
stop :: (game: *Game, voice: Voice_Id) {
    stop(audio_mixer(game), voice);
}

// Stops every voice.
stop_all :: (mixer: *Mixer) {
    for *mixer.voices it.active = false;
}

// Whether the voice is still playing.
is_playing :: (mixer: *Mixer, voice: Voice_Id) -> bool {
    return find_voice(mixer, voice) != null;
}

// How many voices are playing.
voice_count :: (mixer: *Mixer) -> s64 {
    total := 0;
    for mixer.voices if it.active total += 1;
    return total;
}

// Sets a playing voice's volume.
set_volume :: (mixer: *Mixer, voice: Voice_Id, volume: float) {
    v := find_voice(mixer, voice);
    if v v.volume = max(volume, 0);
}

// `set_volume` on a game's mixer.
set_volume :: (game: *Game, voice: Voice_Id, volume: float) {
    set_volume(audio_mixer(game), voice, volume);
}

// Sets a playing voice's pitch (1 is the clip's own speed).
set_pitch :: (mixer: *Mixer, voice: Voice_Id, pitch: float) {
    v := find_voice(mixer, voice);
    if v v.pitch = clamp(pitch, 0.01, 16);
}

// Moves a 3D voice. `dt` (the time since its last position) gives it a velocity for doppler.
set_position :: (mixer: *Mixer, voice: Voice_Id, position: Vec3, dt: float = 0) {
    v := find_voice(mixer, voice);
    if !v return;

    if dt > 0 v.velocity = (position - v.position) * (1 / dt);

    v.position = position;
    v.spatial = true;
}

// Sets the volume of a named bus ("master", "sfx", "music" or one added with `add_bus`). False if
// there is no such bus.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// mixer: Mixer;
// init_mixer(*mixer, *assets);
// defer free_mixer(*mixer);
// assert(set_bus_volume(*mixer, "music", 0.25));
// assert(!set_bus_volume(*mixer, "voice-over", 1));
// ```
set_bus_volume :: (mixer: *Mixer, bus: string, volume: float) -> bool {
    index := find_bus(mixer, bus);
    if index < 0 return false;

    mixer.buses[index].volume = max(volume, 0);
    return true;
}

// `set_bus_volume` on a game's mixer.
set_bus_volume :: (game: *Game, bus: string, volume: float) -> bool {
    return set_bus_volume(audio_mixer(game), bus, volume);
}

// The volume of the master bus.
set_master_volume :: (mixer: *Mixer, volume: float) {
    mixer.buses[BUS_MASTER].volume = max(volume, 0);
}

// Adds a bus and returns its index (-1 when `MAX_BUSES` are in use); returns the existing bus if the
// name is taken.
add_bus :: (mixer: *Mixer, name: string) -> s32 {
    existing := find_bus(mixer, name);
    if existing >= 0 return existing;

    for *mixer.buses {
        if !it.used {
            it.* = .{ name = intern(name), used = true };
            return cast(s32) it_index;
        }
    }

    return -1;
}

// The index of the bus with this name, or -1.
find_bus :: (mixer: *Mixer, name: string) -> s32 {
    for mixer.buses if it.used && it.name == name return cast(s32) it_index;
    return -1;
}

// Makes a bus muffled: sounds on it pass through a one-pole low-pass filter at `hz` (0 turns it off).
set_bus_lowpass :: (mixer: *Mixer, bus: string, hz: float) {
    index := find_bus(mixer, bus);
    if index >= 0 mixer.buses[index].lowpass_hz = max(hz, 0);
}

// Sends part of a bus (0 to 1) into the shared reverb.
set_bus_reverb :: (mixer: *Mixer, bus: string, send: float) {
    index := find_bus(mixer, bus);
    if index >= 0 mixer.buses[index].reverb_send = clamp(send, 0, 1);
}

// Moves the listener. The audio system does this from the `Audio_Listener` entity.
set_listener :: (mixer: *Mixer, position: Vec3, forward: Vec3, right: Vec3, velocity: Vec3 = .{}) {
    mixer.listener.position = position;
    mixer.listener.forward = forward;
    mixer.listener.right = right;
    mixer.listener.velocity = velocity;
}

// The game's mixer, creating it on first use.
audio_mixer :: (game: *Game) -> *Mixer {
    system := cast(*Audio_System) find_service(game, "audio");
    if !system system = enable_audio(game);

    return *system.mixer;
}

// Turns audio on for a game: creates the mixer, adds the `audio` system and, for a game with a
// window, opens the output device (a failure to open it is logged and the game stays silent).
// Calling it again returns the existing system.
enable_audio :: (game: *Game, options := Audio_Options.{}) -> *Audio_System {
    existing := cast(*Audio_System) find_service(game, "audio");
    if existing return existing;

    system := New(Audio_System);
    system.options = options;
    init_mixer(*system.mixer, *game.assets, options.sample_rate, options.max_voices);
    add_service(game, "audio", system, (g: *Game, data: *void) {
        close_audio(cast(*Audio_System) data);
    });
    add_system(game, "audio", .POST_UPDATE, audio_system, edit_mode = true);

    if game.options.window open_audio_device(system);

    return system;
}

// Mixing counters for the profiler and tests.
audio_stats :: (game: *Game) -> Mixer_Stats {
    return audio_mixer(game).stats;
}

// What the game keeps for audio: the mixer and the output.
Audio_System :: struct {
    mixer: Mixer;
    options: Audio_Options;
    output: *Audio_Output; // the device's or an attached sink's; null: headless
    device: *void; // the SDL device, when one is open
    owns_output: bool;
    reopen_wait: float64; // seconds the last look for a lost device waited; 0: none was lost
    reopen_at: float64;
    float_scratch: [] float32;
    have_listener: bool;
    listener_entity: Entity;
}

// The peak of a clip in each of `peaks.count` buckets, 0 to 1. Only some samples of each bucket are
// looked at, so a long clip costs the same as a short one.
//
// ```jai
// clip: Audio_Clip;
// defer release_asset(*clip);
// array_add(*clip.samples, 0.25, -0.5, 0.0, 0.75);
// peaks: [2] float;
// waveform_peaks(*clip, peaks);
// assert(peaks[0] == 0.5 && peaks[1] == 0.75);
// ```
waveform_peaks :: (clip: *Audio_Clip, peaks: [] float) {
    for *peaks it.* = 0;

    frames := ifx clip.channels > 0 then clip.samples.count / clip.channels else 0;
    if frames <= 0 || !peaks.count return;

    for *peaks {
        first := it_index * frames / peaks.count;
        last := max((it_index + 1) * frames / peaks.count, first + 1);
        step := max((last - first) / 16, 1);
        peak := 0.0;
        frame := first;

        while frame < last {
            peak = max(peak, abs(clip.samples[frame * clip.channels]));
            frame += step;
        }

        it.* = min(peak, 1.0);
    }
}

#scope_module

// The system: voices for sources, listener, device feed. Runs every frame, also while paused or
// editing (the mixer is silent then).
audio_system :: (game: *Game) {
    system := cast(*Audio_System) find_service(game, "audio");
    mixer := *system.mixer;
    dt := game.time.dt;

    mixer.paused = game.state != .PLAYING;

    if !mixer.paused {
        update_listener(system, game, dt);
        update_sources(system, game, dt);
    }

    feed_output(system, game.time.real_time);
}

// Follows the `Audio_Listener` entity (the first one found) using its world transform.
update_listener :: (system: *Audio_System, game: *Game, dt: float) {
    world := *game.world;
    mixer := *system.mixer;

    for view: query(world, .[Audio_Listener, World_Matrix]) {
        listeners := column(view, Audio_Listener);
        matrices := column(view, World_Matrix);

        position := matrices[0].transform.position;
        rotation := matrices[0].transform.rotation;
        forward := rotation * Vec3.{ 0, 0, -1 };
        right := rotation * Vec3.{ 1, 0, 0 };

        velocity := Vec3.{};

        if system.have_listener && dt > 0 velocity = (position - mixer.listener.position) * (1 / dt);

        set_listener(mixer, position, forward, right, velocity);
        mixer.listener.gain = listeners[0].gain;
        system.have_listener = true;

        return;
    }
}

// Starts sources that play on start, keeps playing ones in step with their components and
// entities, and stops voices whose entity is gone.
update_sources :: (system: *Audio_System, game: *Game, dt: float) {
    world := *game.world;
    mixer := *system.mixer;

    // Voices of dead entities.
    for *mixer.voices {
        if it.active && is_valid(it.owner) && !alive(world, it.owner) it.active = false;
    }

    for view: query(world, .[Audio_Source]) {
        sources := column(view, Audio_Source);
        list := entities(view);

        for *source: sources {
            e := list[it_index];
            position: Vec3;
            matrix := get(world, e, World_Matrix);

            if matrix position = matrix.transform.position;
            else {
                transform := get(world, e, Transform);
                if transform position = transform.position;
            }

            voice: *Voice;

            if source.voice >= 0 && source.voice < mixer.voices.count {
                candidate := *mixer.voices[source.voice];
                if candidate.active && candidate.owner == e voice = candidate;
            }

            if voice {
                voice.volume = source.volume;
                voice.pitch = clamp(source.pitch, 0.01, 16);
                voice.looping = source.looping;
                voice.min_distance = source.min_distance;
                voice.max_distance = source.max_distance;
                voice.spatial = source.spatial;

                if source.spatial {
                    if dt > 0 voice.velocity = (position - voice.position) * (1 / dt);
                    voice.position = position;
                }
            } else if source.voice >= 0 {
                // It was playing and has ended: do not start it again until the game resets `voice` to -1.
                source.voice = -2;
            } else if source.voice == -1 && source.play_on_start {
                started := start_voice(mixer, .{
                    clip = source.clip, volume = source.volume, pitch = source.pitch, looping = source.looping,
                    spatial = source.spatial, position = position, min_distance = source.min_distance,
                    max_distance = source.max_distance, owner = e });

                if started.generation source.voice = cast(s32) started.index;
            }
        }
    }
}
