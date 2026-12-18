// The WebAudio backend of the Extensions/Audio device (`OS == .WASM`). Every audio call is a host
// procedure the page answers (crates/jai-wasm/js/audio_host.mjs), as WebGPU's are.

#scope_export

// An open playback device and the output feeding it. Keep it at a fixed address while open.
Audio_Device :: struct {
    output: Audio_Output;
    handle: u32; // the page's stream, 0 when closed
    channels: s32;
    error: string; // why the last [open_device] failed, a literal
}

// Opens the page's default playback device for `rate` frames a second of `channels` interleaved
// 16-bit channels and starts it. The page resamples to what its AudioContext runs at. Returns false,
// with `error` set, when the page has no audio host (or no WebAudio) or refuses the format.
// `producer.fill` may be null if you [write] frames yourself. Sound starts at the first key or
// pointer event on the page, as browsers require; frames queue until then.
open_device :: (device: *Audio_Device, rate: s32, channels: s32, producer: Audio_Producer, options := Audio_Output_Options.{}) -> bool {
    device.* = .{};

    if rate <= 0 || channels <= 0 {
        device.error = "rate and channels must be positive";
        return false;
    }

    if !host_has("jai_audio_open") || !host_has("jai_audio_put") || !host_has("jai_audio_queued") || !host_has("jai_audio_clear") || !host_has("jai_audio_pause") || !host_has("jai_audio_close") {
        device.error = "this page provides no audio host";
        return false;
    }

    handle := jai_audio_open(cast(u32) rate, cast(u32) channels);

    if handle == 0 {
        device.error = "the page could not open an audio output";
        return false;
    }

    device.handle = handle;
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
    device.* = .{};
}

#scope_file

// Host procedures (no library: the sandbox resolves them by name).
jai_host_provides :: (name: *u8, count: u64) -> u32 #foreign;
// A stream of interleaved s16 frames; 0 when the page cannot play.
jai_audio_open :: (rate: u32, channels: u32) -> u32 #foreign;
// Queues `frames` whole frames at `data`; 0 when the stream is gone.
jai_audio_put :: (handle: u32, data: *s16, frames: u64) -> u32 #foreign;
// Frames queued and not yet played.
jai_audio_queued :: (handle: u32) -> u64 #foreign;
// Drops every queued frame.
jai_audio_clear :: (handle: u32) #foreign;
// Stops (1) or restarts (0) playing; queued frames stay.
jai_audio_pause :: (handle: u32, paused: u32) #foreign;
// Stops the stream and frees it.
jai_audio_close :: (handle: u32) #foreign;

host_has :: (name: string) -> bool {
    return jai_host_provides(name.data, cast(u64) name.count) != 0;
}

device_put :: (data: *void, samples: [] s16) -> bool {
    device := cast(*Audio_Device) data;

    return jai_audio_put(device.handle, samples.data, cast(u64) (samples.count / device.channels)) != 0;
}

device_queued :: (data: *void) -> s64 {
    device := cast(*Audio_Device) data;

    return cast(s64) jai_audio_queued(device.handle);
}

device_clear :: (data: *void) {
    device := cast(*Audio_Device) data;

    jai_audio_clear(device.handle);
}

device_pause :: (data: *void, paused: bool) {
    device := cast(*Audio_Device) data;

    jai_audio_pause(device.handle, ifx paused then 1 else 0);
}

device_release :: (data: *void) {
    device := cast(*Audio_Device) data;

    if device.handle jai_audio_close(device.handle);

    device.handle = 0;
}
