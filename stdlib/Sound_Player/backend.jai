#assert OS == .WINDOWS || OS == .MACOS || OS == .LINUX, "Sound_Player has an audio backend on Windows, macOS and Linux only";

// The output's sampling rate on macOS and Windows, in frames per second.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:46:21], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:25:52]
#if OS == .MACOS || OS == .WINDOWS OUTPUT_SAMPLING_RATE :: 44100;

// Opens the output device and returns what it settled on.
//
// The result's `initted` is false when `config.seconds_to_fill_ahead` is not a positive number, the
// device prefers a channel count other than 2, 6 or 8, or the device cannot be opened. Calling it again
// while a device is open returns the current properties, with `initted` false if the device was lost.
// `config.seconds_to_fill_ahead` (seconds) sets the least audio kept queued, in whole frames.
// Sources: [@jblow-stream-2021-11-24-make-bananas-run-again-sorry-fake, 0:23:54]
backend_init :: (config: Sound_Player_Config) -> Output_Properties {
    lock_producer();
    defer finish_backend_call();

    if output_handle {
        existing := properties;
        if device_lost existing.initted = false;
        return existing;
    }

    result: Output_Properties;
    if !is_finite(config.seconds_to_fill_ahead) || config.seconds_to_fill_ahead <= 0 return result;

    channels := audio_output_preferred_channels();
    STEREO :: 2;
    SURROUND_5_1 :: 6;
    SURROUND_7_1 :: 8;

    if channels != STEREO && channels != SURROUND_5_1 && channels != SURROUND_7_1 return result;

    error: s32;

    output_handle = audio_output_open(native_rate, channels, *error);
    if !output_handle return result;

    result.initted = true;
    result.num_channels = audio_output_channels(output_handle);
    result.output_sampling_rate = audio_output_rate(output_handle);
    result.channel_names = .{ result.num_channels, channel_names.data };
    initialize_panning_vectors();
    if result.num_channels == SURROUND_5_1 active_vbap_arcs = vbap_arcs_surround6;
    else if result.num_channels == SURROUND_7_1 active_vbap_arcs = vbap_arcs_surround8;
    else active_vbap_arcs = .{};

    properties = result;
    backend_config = config;
    next_device_poll = 0;
    device_paused = false;
    device_lost = false;
    restart_after_fill = false;
    capacity := min(audio_output_capacity(output_handle), cast(s64) 8 * staging.count);
    if capacity < result.num_channels * 2 {
        close_output_device();
        return .{};
    }

    frames := min(cast(float64) capacity / (result.num_channels * 2), cast(float64) config.seconds_to_fill_ahead * result.output_sampling_rate);

    minimum_bytes = max(cast(s64) 1, cast(s64) frames) * result.num_channels * 2;

    return result;
}

#scope_module
close_output_device :: () -> bool {
    status: s32;
    if output_handle status = audio_output_close(output_handle);

    if status != 0 {
        properties.initted = false;
        device_lost = true;
        device_error = status;
        device_notice |= 1;

        return false;
    }

    output_handle = null;
    properties = .{};
    minimum_bytes = 0;
    region_locked = false;
    locked_bytes = 0;
    restart_after_fill = false;
    device_paused = false;
    device_lost = false;
    device_notice = 0;

    return true;
}

#scope_export

#if OS == .WINDOWS || OS == .MACOS {
    // Returns how many bytes lie from `rear` forward to `front` in a ring buffer of `buffer_len` bytes.
    //
    // Positions are byte offsets in `0..buffer_len - 1`, and the result wraps past the end when `front` is
    // before `rear`. Stops the program on an out-of-range position.
    // Sources: [@jblow-stream-2019-01-29-compiler-programming-7, 2:07:25]
    get_bytes_between :: (front: $T, rear: T, buffer_len: T) -> T {
        assert(buffer_len > 0 && front >= 0 && rear >= 0 && front < buffer_len && rear < buffer_len);
        if front >= rear return front - rear;
        return buffer_len - rear + front;
    }
}

#scope_module
report_backend_notice :: () {
    lock_producer();
    notice := device_notice;
    error := device_error;

    device_notice = 0;
    unlock_producer();
    if (notice & 1) != 0 context.logger(tprint("Sound_Player: output unavailable (%); retrying\n", error), context.logger_data, Log_Info.{ common_flags = .ERROR });
    if (notice & 2) != 0 context.logger("Sound_Player: output restored\n", context.logger_data, Log_Info.{});
}

backend_can_fill :: () -> bool {
    return output_handle != null && !device_lost && !device_paused && !region_locked;
}

// How many more fill regions the output takes before one plays out. A full queue is
// backpressure, not a lost device: the producer waits for its next turn.
backend_free_slots :: () -> s64 {
    lock_producer();
    defer unlock_producer();
    if !output_handle || device_lost return 0;

    slots := audio_output_free_slots(output_handle);
    if slots < 0 return 0;

    return slots;
}

backend_current_rate :: () -> s64 {
    if !output_handle || device_lost return 0;
    return properties.output_sampling_rate;
}

output_channel_count :: () -> s32 {
    if properties.num_channels == 0 return 2;
    return properties.num_channels;
}

audio_wall_time :: () -> float64 {
    time := audio_output_clock();
    assert(time >= 0, "audio monotonic clock failed");
    return time;
}

start_output_if_possible :: () -> bool {
    return output_handle != null && audio_output_play(output_handle) == 0;
}

output_sampling_rate :: () -> s64 {
    return properties.output_sampling_rate;
}

#scope_module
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
audio_output_device :: (index: s32, name: *u8, capacity: s32) -> s32 #foreign native;
audio_output_buffered :: (output: *void) -> s64 #foreign native;
audio_output_free_slots :: (output: *void) -> s32 #foreign native;
audio_output_submit :: (output: *void, bytes: *u8, count: s32) -> s32 #foreign native;
audio_output_play :: (output: *void) -> s32 #foreign native;
audio_output_clock :: () -> float64 #foreign native;
audio_output_rate :: (output: *void) -> s32 #foreign native;
audio_output_channels :: (output: *void) -> s32 #foreign native;
audio_output_preferred_channels :: () -> s32 #foreign native;
audio_output_capacity :: (output: *void) -> s64 #foreign native;
audio_output_poll :: (output: *void, allow_background: s32) -> s32 #foreign native;
audio_output_last_error :: (output: *void) -> s32 #foreign native;

#if OS == .LINUX native_rate: s32 : LINUX_OUTPUT_RATE;
else native_rate: s32 : OUTPUT_SAMPLING_RATE;
output_handle: *void;
properties: Output_Properties;
minimum_bytes: s64;
channel_names := string.["front left", "front right", "center", "subwoofer", "rear left", "rear right", "extend left", "extend right"];
staging: [96000] u8;
region_locked := false;
locked_bytes: s64;
output_devices: [..] Audio_Endpoint;
device_names: [..] string;
device_snapshots: [..][] Audio_Endpoint;
backend_config: Sound_Player_Config;
next_device_poll: float64;
device_paused := false;
device_lost := false;
restart_after_fill := false;
device_notice: s32;
device_error: s32;

lose_output_device :: (error: s32) {
    device_error = error;
    if !device_lost device_notice |= 1;

    if region_locked {
        device_lost = true;
        return;
    }

    if output_handle {
        status := audio_output_close(output_handle);
        if status != 0 {
            device_lost = true;
            device_error = status;
            next_device_poll = audio_wall_time() + 0.25;
            return;
        }

        output_handle = null;
    }

    device_lost = false;
    next_device_poll = audio_wall_time() + 0.25;
    restart_after_fill = false;
}

service_output_device :: () {
    if !properties.initted || region_locked return;

    now := audio_wall_time();
    if now < next_device_poll return;

    next_device_poll = now + 0.25;

    if device_lost {
        lose_output_device(device_error);
        if output_handle return;
    }

    if !output_handle {
        next_device_poll = now + 0.25;
        error: s32;

        output_handle = audio_output_open(cast(s32) properties.output_sampling_rate, properties.num_channels, *error);
        if !output_handle {
            device_error = error;
            return;
        }

        restart_after_fill = true;
        device_notice |= 2;
    }

    state := audio_output_poll(output_handle, cast(s32) backend_config.audible_when_window_is_not_in_focus);

    device_paused = state == 1;
    if state == 2 lose_output_device(audio_output_last_error(output_handle));
}

count_output_bytes :: () -> s64, s64 {
    lock_producer();
    defer finish_backend_call();
    service_output_device();
    if device_lost return 0, minimum_bytes;
    if !output_handle return 0, minimum_bytes;

    bytes := audio_output_buffered(output_handle);
    if bytes < 0 {
        lose_output_device(cast(s32) bytes);
        return 0, minimum_bytes;
    }

    return bytes, minimum_bytes;
}
