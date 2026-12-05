#assert OS == .WINDOWS || OS == .MACOS || OS == .LINUX, "Sound_Player has an audio backend on Windows, macOS and Linux only";

// The Linux output's sampling rate, in frames per second.
#if OS == .LINUX MY_SAMPLING_RATE :: 48000;
// The output's sampling rate on macOS and Windows, in frames per second.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:46:21], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:25:52]
#if OS == .MACOS || OS == .WINDOWS OUTPUT_SAMPLING_RATE :: 44100;
// How many frames each fill of the macOS output buffer holds: half a second.
#if OS == .MACOS FILL_BUFFER_SIZE_IN_SAMPLES :: OUTPUT_SAMPLING_RATE / 2;
// How many frames each fill of the Windows output buffer holds.
#if OS == .WINDOWS FILL_BUFFER_SIZE_IN_SAMPLES :: 24000;

// Lists the audio outputs the system offers, in the order the backend reports them.
//
// Returns the previous list when the set of names is unchanged, and also when the query fails (the
// failure is logged on the next notice report). A changed list is a new snapshot; earlier snapshots stay
// valid, so a caller may keep the slice.
backend_get_devices :: () -> [] Output_Device {
    lock_producer();
    defer finish_backend_call();
    push_allocator(context.default_allocator);
    candidates: [..] Output_Device;
    index: s32;

    while true {
        name: [1024] u8;
        status := audio_output_device(index, name.data, cast(s32) name.count);

        if status < 0 {
            device_error = status;
            device_notice |= 1;
            array_free(candidates);
            return output_devices;
        }

        if status == 0 break;

        device: Output_Device;
        label := to_string(name);

        for stored: device_names if stored == label {
            device.name = stored;
            break;
        }

        if device.name.count == 0 {
            device.name = copy_string(label);
            array_add(*device_names, device.name);
        }

        device.device_index = index;
        array_add(*candidates, device);
        index += 1;
    }

    same := candidates.count == output_devices.count;
    if same for i: 0..candidates.count - 1 if candidates[i].name != output_devices[i].name same = false;

    if same {
        array_free(candidates);
        return output_devices;
    }

    // Retain prior returned snapshots: callers may still hold their slices.
    array_add(*device_snapshots, candidates);
    output_devices = candidates;

    return output_devices;
}

// Opens the output device and returns what it settled on.
//
// The result's `initted` is false when `config.seconds_to_fill_ahead` is not a positive number, the
// device prefers a channel count other than 2, 6 or 8, or the device cannot be opened. Calling it again
// while a device is open returns the current properties, with `initted` false if the device was lost.
// `config.seconds_to_fill_ahead` (seconds) sets the least audio kept queued, in whole frames.
// Sources: [@jblow-stream-2021-11-24-make-bananas-run-again-sorry-fake, 0:23:54]
backend_init :: (config: Sound_Player_Config) -> Backend_Properties {
    lock_producer();
    defer finish_backend_call();

    if output_handle {
        existing := properties;
        if device_lost existing.initted = false;
        return existing;
    }

    result: Backend_Properties;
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
    if result.num_channels == SURROUND_5_1 arcs = arcs_6ch;
    else if result.num_channels == SURROUND_7_1 arcs = arcs_8ch;
    else arcs = .{};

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

#if OS == .WINDOWS {
    // Returns the bytes queued in the output but not yet played, and the least that should stay queued.
    //
    // Both counts are in bytes of 16-bit interleaved samples. Returns 0 queued bytes when the device is lost.
    backend_count_buffered_bytes :: () -> (currently_buffered: s64, minimum_prebuffered: s64) {
        return count_output_bytes();
    }
} else #if OS == .MACOS {
    // Returns the bytes queued in the output but not yet played, and the least that should stay queued.
    //
    // Both counts are in bytes of 16-bit interleaved samples. Returns 0 queued bytes when the device is lost.
    backend_count_buffered_bytes :: () -> (currently_buffered: s64, minimum_prebuffered_bytes: s64) {
        return count_output_bytes();
    }
} else #if OS == .LINUX {
    // Returns the bytes queued in the output but not yet played, and the least that should stay queued.
    //
    // Both counts are in bytes of 16-bit interleaved samples. Returns 0 queued bytes when the device is lost.
    backend_count_buffered_bytes :: () -> (buffered_bytes: s64, minimum_prebuffered_bytes: s64) {
        return count_output_bytes();
    }
}

// Reserves `bytes_to_lock` bytes of the output for the mixer to write, and returns them in `buffer0`.
//
// The second result is false, with empty regions, when there is no usable device, a region is already
// locked, `bytes_to_lock` is not positive, exceeds the staging buffer, or is not a whole number of frames
// (channels times 2 bytes). `buffer1` is always empty. Pass the result to [backend_release_fill_regions].
backend_lock_fill_regions :: (bytes_to_lock: s64) -> Fill_Region_Result, bool {
    lock_producer();
    defer unlock_producer();
    result: Fill_Region_Result;
    if !output_handle || device_lost return result, false;
    if region_locked || bytes_to_lock <= 0 || bytes_to_lock > staging.count || bytes_to_lock % (properties.num_channels * 2) != 0 return result, false;

    region_locked = true;
    locked_bytes = bytes_to_lock;
    result.buffer0 = .{ bytes_to_lock, staging.data };

    return result, true;
}

// Submits the region that [backend_lock_fill_regions] returned to the output and unlocks it.
//
// Stops the program if `result` is not the locked region. A failed submit marks the device lost. Starts
// playback if a restart was pending.
backend_release_fill_regions :: (result: Fill_Region_Result) {
    lock_producer();
    defer finish_backend_call();
    assert(output_handle && region_locked);
    assert(result.buffer0.data == staging.data && result.buffer0.count == locked_bytes && result.buffer1.count == 0, "invalid audio fill region release");

    if device_lost {
        region_locked = false;
        locked_bytes = 0;
        lose_output_device(device_error);
        return;
    }

    status := audio_output_submit(output_handle, result.buffer0.data, cast(s32) result.buffer0.count);

    region_locked = false;
    locked_bytes = 0;

    if status != 0 {
        lose_output_device(status);
        return;
    }

    if restart_after_fill {
        restart_after_fill = false;
        status = audio_output_play(output_handle);
        if status != 0 lose_output_device(status);
    }
}

// Starts or resumes playback on the output device. A failure marks the device lost.
backend_play :: () {
    lock_producer();
    defer finish_backend_call();
    assert(output_handle != null, "audio output is not initialized");
    status := audio_output_play(output_handle);

    if status != 0 lose_output_device(status);
}

// Returns whether the program has to call the player's update itself even when the player mixes on its own
// thread: true except on Linux.
backend_needs_async_update_from_main_thread :: () -> bool {
    #if OS == .LINUX return false;
    return true;
}

// Closes the output device. If closing fails, the device is marked lost and keeps its handle.
backend_shutdown :: () {
    lock_producer();
    defer finish_backend_call();
    close_output_device();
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

#scope_file
native :: #library "jai_audio_output";

#if OS == .MACOS {
    link_audiotoolbox :: #library,system,link_always "AudioToolbox"; @native(external)
    link_coreaudio :: #library,system,link_always "CoreAudio"; @native(external)
    link_corefoundation :: #library,system,link_always "CoreFoundation"; @native(external)
    link_appkit :: #library,system,link_always "AppKit"; @native(external)
    link_coregraphics :: #library,system,link_always "CoreGraphics"; @native(external)
}

#if OS == .WINDOWS {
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

#if OS == .LINUX native_rate: s32 : MY_SAMPLING_RATE;
else native_rate: s32 : OUTPUT_SAMPLING_RATE;
output_handle: *void;
properties: Backend_Properties;
minimum_bytes: s64;
channel_names := string.["front left", "front right", "center", "subwoofer", "rear left", "rear right", "extend left", "extend right"];
staging: [96000] u8;
region_locked := false;
locked_bytes: s64;
output_devices: [..] Output_Device;
device_names: [..] string;
device_snapshots: [..][] Output_Device;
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
