// The native backend of the Extensions/Audio device: the system's own audio API through the standard
// library's audio output (`jai_audio_output`, which Sound_Player also plays through). Windows uses
// WASAPI, macOS an AudioQueue, and Linux PulseAudio (PipeWire serves it too) when a server answers,
// else ALSA's default device. Set `JAI_AUDIO_ALSA_DEVICE` to play through a named ALSA device instead.

#scope_export

// An open playback device and the output feeding it. Keep it at a fixed address while open.
Audio_Device :: struct {
    output: Audio_Output;
    handle: *AudioOutput;
    channels: s32;
    playing: bool; // the device has been started (after the first frames arrived)
    error: string; // why the last [open_device] failed
    error_code: s32; // the system's code for it, when there is one
}

// Opens the default playback device for `rate` frames a second of `channels` interleaved 16-bit
// channels and starts it. Returns false, with `error` set, when there is no usable device.
// `producer.fill` may be null if you [write] frames yourself.
open_device :: (device: *Audio_Device, rate: s32, channels: s32, producer: Audio_Producer, options := Audio_Output_Options.{}) -> bool {
    device.* = .{};

    if rate <= 0 || channels <= 0 || channels > 8 {
        device.error = "rate must be positive and channels 1 to 8";
        return false;
    }

    code: s32;

    device.handle = audio_output_open(rate, channels, *code);

    if !device.handle {
        device.error = "no audio device could be opened";
        device.error_code = code;
        return false;
    }

    // Every backend converts rates, so the device plays at the rate asked for. One that did not
    // would play the producer's frames at the wrong pitch.
    if audio_output_rate(device.handle) != rate {
        release_handle(device);
        device.error = "the audio device cannot play at that rate";
        return false;
    }

    device.channels = channels;

    sink: Audio_Sink;

    sink.data = device;
    sink.put = device_put;
    sink.queued = device_queued;
    sink.clear = device_clear;
    sink.pause = device_pause;
    sink.close = device_release;
    device.output = make_output(sink, producer, rate, channels, fitted_options(options, rate, channels));

    return true;
}

// Stops the device and frees everything. Safe on a device that failed to open.
close_device :: (device: *Audio_Device) {
    close_output(*device.output);
    release_handle(device);
    device.* = .{};
}

#scope_file

// The most bytes `audio_output_submit` takes at once: one buffer of the system's queue.
SUBMIT_BYTES :: 96000;

// `options` with the defaults filled in and each size cut to what the system's queue takes: a chunk is one of its
// buffers, and the queue stays within four of them, half of those a macOS queue has.
fitted_options :: (options: Audio_Output_Options, rate: s32, channels: s32) -> Audio_Output_Options {
    most := cast(s64) SUBMIT_BYTES / (channels * size_of(s16));
    fitted := options;

    if fitted.queue_frames <= 0 fitted.queue_frames = max(cast(s64) 1, cast(s64) rate / 20);

    fitted.queue_frames = min(fitted.queue_frames, 4 * most);

    if fitted.chunk_frames <= 0 fitted.chunk_frames = max(cast(s64) 1, cast(s64) rate / 100);

    fitted.chunk_frames = clamp(fitted.chunk_frames, max(cast(s64) 1, fitted.queue_frames / 4), most);

    return fitted;
}

device_put :: (data: *void, samples: [] s16) -> bool {
    device := cast(*Audio_Device) data;
    if !device.handle return false;

    if audio_output_submit(device.handle, cast(*u8) samples.data, cast(s32) (samples.count * size_of(s16))) != 0 return false;

    // The device starts with its first frames, so it never runs empty before them.
    if !device.playing {
        if audio_output_play(device.handle) != 0 return false;

        device.playing = true;
    }

    return true;
}

device_queued :: (data: *void) -> s64 {
    device := cast(*Audio_Device) data;
    if !device.handle return 0;

    bytes := audio_output_buffered(device.handle);

    if bytes < 0 return 0;

    return bytes / (size_of(s16) * device.channels);
}

device_clear :: (data: *void) {
    device := cast(*Audio_Device) data;

    if device.handle audio_output_clear(device.handle);
}

device_pause :: (data: *void, paused: bool) {
    device := cast(*Audio_Device) data;

    if device.handle audio_output_set_active(device.handle, xx !paused);
}

device_release :: (data: *void) {
    release_handle(cast(*Audio_Device) data);
}

// Closes the system stream. A close that reports an error has still released the system's side,
// and only the library's own record is left, which a second close frees.
release_handle :: (device: *Audio_Device) {
    if !device.handle return;

    if audio_output_close(device.handle) != 0 audio_output_close(device.handle);

    device.handle = null;
    device.playing = false;
}

Native_Output :: #import "internal/bindings/audio-output";

using,only(AudioOutput, audio_output_open, audio_output_close, audio_output_rate, audio_output_buffered, audio_output_submit,
           audio_output_play, audio_output_clear, audio_output_set_active) Native_Output;
