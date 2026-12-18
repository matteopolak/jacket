// The native backend of the Extensions/Audio device: the system's own audio API through the standard
// library's audio output (`jai_audio_output`, which Sound_Player also plays through). Windows uses
// WASAPI, macOS an AudioQueue, and Linux PulseAudio (PipeWire serves it too) when a server answers,
// else ALSA's default device. Set `JAI_AUDIO_ALSA_DEVICE` to play through a named ALSA device instead.

#scope_export

// An open playback device and the output feeding it. Keep it at a fixed address while open.
Audio_Device :: struct {
    output: Audio_Output;
    handle: *void;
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
    device.output = make_output(sink, producer, rate, channels, options);

    return true;
}

// Stops the device and frees everything. Safe on a device that failed to open.
close_device :: (device: *Audio_Device) {
    close_output(*device.output);
    release_handle(device);
    device.* = .{};
}

#scope_file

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

native :: #library "jai_audio_output";

#if OS == .MACOS {
    link_audiotoolbox :: #library,system,link_always "AudioToolbox"; @native(external)
    link_coreaudio :: #library,system,link_always "CoreAudio"; @native(external)
    link_corefoundation :: #library,system,link_always "CoreFoundation"; @native(external)
    link_appkit :: #library,system,link_always "AppKit"; @native(external)
    link_coregraphics :: #library,system,link_always "CoreGraphics"; @native(external)
}

#if OS == .WINDOWS {
    link_ole32 :: #library,system,link_always "ole32"; @native(external)
    link_winmm :: #library,system,link_always "winmm"; @native(external)
    link_user32 :: #library,system,link_always "user32"; @native(external)
}

#if OS == .LINUX link_asound :: #library,system,link_always "asound"; @native(external)

audio_output_open :: (rate: s32, channels: s32, error: *s32) -> *void #foreign native;
audio_output_close :: (output: *void) -> s32 #foreign native;
audio_output_rate :: (output: *void) -> s32 #foreign native;
audio_output_buffered :: (output: *void) -> s64 #foreign native;
audio_output_submit :: (output: *void, bytes: *u8, count: s32) -> s32 #foreign native;
audio_output_play :: (output: *void) -> s32 #foreign native;
audio_output_clear :: (output: *void) -> s32 #foreign native;
audio_output_set_active :: (output: *void, active: s32) -> s32 #foreign native;
