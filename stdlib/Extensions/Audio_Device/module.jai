// Plays an [Audio_Output] on the system's default audio device, through SDL3's audio streams.
// `Extensions/Audio_Output` holds the buffering, pause and seek logic and runs without a device; this
// module is the sink that sends its frames to hardware.
//
// ```jai,no_run
// #import "Extensions/Audio_Output";
//
// fill :: (data: *void, out: [] s16) -> s64 {
//     for *out it.* = 0;
//     return out.count;
// }
//
// device: Audio_Device;
// if open_device(*device, 48000, 2, .{ null, fill, null }) {
//     defer close_device(*device);
//     feed(*device.output); // call this every few milliseconds
//     pause(*device.output);
// }
// ```
//
// Pause and seek reach the device before they return. After [pause] the device stops pulling at
// once. [seek] clears the stream's queue; what the device itself already took (a buffer of a few
// milliseconds, set by the driver) may still sound. [position] counts frames still queued in the
// stream as unplayed, so it can run ahead of what is audible by that device buffer.

#assert OS == .MACOS || OS == .WINDOWS || OS == .LINUX "Extensions/Audio_Device builds for macOS, Linux and Windows, where Extensions/SDL3 runs";

#import "Basic";
#import "Extensions/SDL3";
#import "Extensions/Audio_Output";

// An open playback device and the output feeding it. Keep it at a fixed address while open.
Audio_Device :: struct {
    output: Audio_Output;
    stream: *SDL_AudioStream;
    channels: s32;
    audio_started: bool;
    error: string; // why the last [open_device] failed, owned by SDL; valid until the next SDL call
}

// Opens the default playback device for `rate` frames a second of `channels` interleaved 16-bit
// channels (SDL converts to what the hardware wants) and starts it. Returns false, with `error` set,
// when there is no usable device. `producer.fill` may be null if you [write] frames yourself.
open_device :: (device: *Audio_Device, rate: s32, channels: s32, producer: Audio_Producer, options := Audio_Output_Options.{}) -> bool {
    device.* = .{};

    if rate <= 0 || channels <= 0 {
        device.error = "rate and channels must be positive";
        return false;
    }

    if !SDL_InitSubSystem(SDL_INIT_AUDIO) {
        device.error = to_string(SDL_GetError());
        return false;
    }

    device.audio_started = true;
    spec: SDL_AudioSpec;

    spec.format = SDL_AUDIO_S16;
    spec.channels = channels;
    spec.freq = rate;
    device.stream = SDL_OpenAudioDeviceStream(SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, *spec, null, null);

    if !device.stream {
        device.error = to_string(SDL_GetError());
        SDL_QuitSubSystem(SDL_INIT_AUDIO);
        device.audio_started = false;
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
    device.output = make_output(sink, producer, rate, channels, options);

    // Devices open paused.
    if !SDL_ResumeAudioStreamDevice(device.stream) {
        device.error = to_string(SDL_GetError());
        close_device(device);
        return false;
    }

    return true;
}

// Stops the device and frees everything. Safe on a device that failed to open.
close_device :: (device: *Audio_Device) {
    close_output(*device.output);
    device.* = .{};
}

#scope_file

device_put :: (data: *void, samples: [] s16) -> bool {
    device := cast(*Audio_Device) data;

    return SDL_PutAudioStreamData(device.stream, samples.data, cast(s32) (samples.count * size_of(s16)));
}

device_queued :: (data: *void) -> s64 {
    device := cast(*Audio_Device) data;
    bytes := SDL_GetAudioStreamQueued(device.stream);

    if bytes < 0 return 0;

    return bytes / (size_of(s16) * device.channels);
}

device_clear :: (data: *void) {
    device := cast(*Audio_Device) data;

    SDL_ClearAudioStream(device.stream);
}

device_pause :: (data: *void, paused: bool) {
    device := cast(*Audio_Device) data;

    if paused SDL_PauseAudioStreamDevice(device.stream);
    else SDL_ResumeAudioStreamDevice(device.stream);
}

device_release :: (data: *void) {
    device := cast(*Audio_Device) data;

    if device.stream SDL_DestroyAudioStream(device.stream);
    if device.audio_started SDL_QuitSubSystem(SDL_INIT_AUDIO);

    device.stream = null;
    device.audio_started = false;
}
