Out :: #import "Extensions/Audio_Output";
Dev :: #import "Extensions/Audio_Device";

// Everything is mixed to stereo at this rate; the device converts to what the hardware wants.
OUTPUT_RATE :: 44100;

Playback :: struct {
    reader: Audio.Reader;
    mixer: Mixer;
    audio: Dev.Audio_Device;
    opened: bool;
    device: bool;
    paused: bool = true;
    volume: float = 0.6;
    position: float64;
    error: string;
}

// `p` must stay at one address while the device is open: the device calls back into it.
init_playback :: (p: *Playback) -> bool {
    producer := Out.Audio_Producer.{ p, producer_fill, producer_seek };

    p.device = Dev.open_device(*p.audio, OUTPUT_RATE, 2, producer);
    if p.device Out.pause(*p.audio.output);

    return p.device;
}

close_track :: (p: *Playback) {
    if p.device Out.pause(*p.audio.output);

    if p.opened {
        free_mixer(*p.mixer);
        Audio.close(*p.reader);
    }

    p.opened = false;
    p.paused = true;
    p.position = 0;
}

close_playback :: (p: *Playback) {
    close_track(p);
    if p.device Dev.close_device(*p.audio);
    p.device = false;
}

open_track :: (p: *Playback, path: string) -> bool {
    close_track(p);
    p.error = "";
    if !p.device {
        p.error = "No audio output device; library and waveforms remain available.";
        return false;
    }

    if !Audio.open(*p.reader, path) {
        p.error = "Cannot decode this recording.";
        return false;
    }

    p.opened = true;
    init_mixer(*p.mixer, *p.reader, OUTPUT_RATE);
    Out.seek(*p.audio.output, 0);
    p.paused = false;
    Out.resume(*p.audio.output);
    pump(p);

    return true;
}

// Takes effect at once: what the device had queued is dropped, not played out.
seek_playback :: (p: *Playback, seconds: float64) {
    if !p.opened return;

    Out.seek(*p.audio.output, cast(s64) (max(seconds, cast(float64) 0) * OUTPUT_RATE));
    p.position = cast(float64) Out.position(*p.audio.output) / OUTPUT_RATE;
}

// Stops or restarts the device itself, so the change is heard at once.
toggle_pause :: (p: *Playback) {
    p.paused = !p.paused;
    if !p.device return;

    if p.paused Out.pause(*p.audio.output);
    else Out.resume(*p.audio.output);
}

// Keeps the device fed and the position current. Returns true once every frame has been heard.
pump :: (p: *Playback) -> bool {
    if !p.opened return false;

    output := *p.audio.output;

    Out.feed(output);

    if p.mixer.failed || Out.has_failed(output) {
        p.error = "Read or decode failed; playback stopped.";
        Out.pause(output);
        p.paused = true;
        return false;
    }

    if Out.is_finished(output) {
        p.position = cast(float64) p.reader.frames / p.reader.rate;
        return true;
    }

    p.position = cast(float64) Out.position(output) / OUTPUT_RATE;

    return false;
}

#scope_file

// The mixer feeds the output on demand, at the current volume. The ring holds a fifth of a second,
// so a volume change is heard after that much audio.
producer_fill :: (data: *void, out: [] s16) -> s64 {
    p := cast(*Playback) data;
    if !p.opened return 0;

    frames := mix(*p.mixer, out, p.volume);

    if p.mixer.failed return -1;

    return frames;
}

producer_seek :: (data: *void, frame: s64) -> bool {
    p := cast(*Playback) data;
    if !p.opened return true;

    seek_mixer(*p.mixer, cast(float64) frame / OUTPUT_RATE);

    return true;
}
