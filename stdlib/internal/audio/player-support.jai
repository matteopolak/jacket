#scope_module

// Parts of Sound_Player that its streams, mixer and output share and that are not part of its public surface.

// The number of `Audio_Channel` values.
OUTPUT_CHANNEL_CAP :: #run enum_highest_value(Audio_Channel) + 1;

// One frame of float samples, one per channel.
Sample_Frame :: struct {
    channels: [MAX_CHANNELS_PER_SOUND] float;
}

// What a backend reports about the output it opened.
Output_Properties :: struct {
    initted := false;

    num_channels: s32;
    channel_names: [] string;

    output_sampling_rate: s32;
}

// How many frames each fill of the macOS output buffer holds: half a second.
#if OS == .MACOS MIX_BLOCK_FRAMES :: OUTPUT_SAMPLING_RATE / 2;

// The Linux output's sampling rate, in frames per second.
#if OS == .LINUX LINUX_OUTPUT_RATE :: 48000;

// An audio output the system offers: its `name`, the `hints` the backend gives for it and its
// `device_index`.
Audio_Endpoint :: struct {
    name: string;
    hints: [] string;
    device_index: s64;
}

// The square root of 2 divided by 2.
HALF_SQRT_2: float : 0.7071067;

// Adds stereo gains for a source heard from `plane_dir` to outputs 0 (left) and 1 (right) of `target`.
//
// `plane_dir.y` is the side (positive is left). A source behind the listener pans to the same side as
// its mirror image in front. The pair is scaled to unit power, then multiplied by `gain_scale`. A
// `.SPATIALIZED` stream close to the listener spreads toward both speakers.
blend_target_from_mono :: (stream: *Sound_Stream, plane_dir: Vector2, gain_scale: float, target: *Scale_Mapping) {
    ahead := abs(plane_dir.x) * HALF_SQRT_2;
    aside := plane_dir.y * HALF_SQRT_2;
    left := max(ahead + aside, 0.0);
    right := max(ahead - aside, 0.0);

    if stream.user_flags & .SPATIALIZED bias_stereo_dots_by_proximity(*left, *right, target_closeness(stream));

    // A base level keeps directions that neither ear covers audible.
    left += 0.5;
    right += 0.5;
    magnitude := sqrt(left * left + right * right);

    target.source_scale_for_this_output_index[0] += left * gain_scale / magnitude;
    target.source_scale_for_this_output_index[1] += right * gain_scale / magnitude;
}

// Adds stereo gains for input channel `n` of a multichannel stream, turning the direction by that
// channel's source direction. Stops the program if `n` is not a channel of the stream.
blend_target_from_multichannel :: (stream: *Sound_Stream, plane_dir: Vector2, n: s64, gain_scale: float) {
    assert(n >= 0 && n < stream.num_channels);
    direction := channel_plane_direction(stream, plane_dir, n);
    blend_target_from_mono(stream, direction, gain_scale, *stream.input_scale_mappings[n]);
}

// Moves both values toward 1 by the fraction `closeness`, which is clamped to 0 to 1.
bias_stereo_dots_by_proximity :: (dot_left: *float, dot_right: *float, closeness: float) {
    amount := clamp(closeness, 0.0, 1.0);
    dot_left.* += (1 - dot_left.*) * amount;
    dot_right.* += (1 - dot_right.*) * amount;
}

// The arcs of the speaker layout in use.
active_vbap_arcs: [] Vbap_Arc;

// The arcs between neighbouring speakers of the 6-channel layout, which sounds are panned along.
vbap_arcs_surround6 := Vbap_Arc.[
    .{ .CENTER, .FRONT_LEFT, .{} },
    .{ .FRONT_LEFT, .REAR_LEFT, .{} },
    .{ .REAR_LEFT, .REAR_RIGHT, .{} },
    .{ .REAR_RIGHT, .FRONT_RIGHT, .{} },
    .{ .FRONT_RIGHT, .CENTER, .{} }
];

// The arcs between neighbouring speakers of the 8-channel layout, which sounds are panned along.
vbap_arcs_surround8 := Vbap_Arc.[
    .{ .CENTER, .FRONT_LEFT, .{} },
    .{ .FRONT_LEFT, .REAR_LEFT, .{} },
    .{ .REAR_LEFT, .EXTEND_LEFT, .{} },
    .{ .EXTEND_LEFT, .EXTEND_RIGHT, .{} },
    .{ .EXTEND_RIGHT, .REAR_RIGHT, .{} },
    .{ .REAR_RIGHT, .FRONT_RIGHT, .{} },
    .{ .FRONT_RIGHT, .CENTER, .{} }
];

// Lists the audio outputs the system offers, in the order the backend reports them.
//
// Returns the previous list when the set of names is unchanged, and also when the query fails (the
// failure is logged on the next notice report). A changed list is a new snapshot; earlier snapshots stay
// valid, so a caller may keep the slice.
output_list_endpoints :: () -> [] Audio_Endpoint {
    lock_producer();
    defer finish_backend_call();
    push_allocator(context.default_allocator);
    candidates: [..] Audio_Endpoint;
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

        device: Audio_Endpoint;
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

// Reserves `bytes_to_lock` bytes of the output for the mixer to write, and returns them in `buffer0`.
//
// The second result is false, with empty regions, when there is no usable device, a region is already
// locked, `bytes_to_lock` is not positive, exceeds the staging buffer, or is not a whole number of frames
// (channels times 2 bytes). `buffer1` is always empty. Pass the result to [output_close_fill_regions].
output_open_fill_regions :: (bytes_to_lock: s64) -> Fill_Region_Result, bool {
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

// Returns whether the program has to call the player's update itself even when the player mixes on its own
// thread: true except on Linux.
output_wants_main_thread_pump :: () -> bool {
    #if OS == .LINUX return false;
    return true;
}

// Submits the region that [output_open_fill_regions] returned to the output and unlocks it.
//
// Stops the program if `result` is not the locked region. A failed submit marks the device lost. Starts
// playback if a restart was pending.
output_close_fill_regions :: (result: Fill_Region_Result) {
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

// Moves every channel gain of `stream` one sample toward its target, by at most `dvolume_dsample`.
settle_gains :: (stream: *Sound_Stream) {
    for *mapping: stream.input_scale_mappings {
        for output: 0..OUTPUT_CHANNELS_MAX - 1 {
            desired := mapping.source_scale_for_this_output_index[output];
            current := mapping.interpolated_source_scale_for_this_output_index[output];
            step := abs(mapping.dvolume_dsample[output]);

            if current < desired current = min(desired, current + step);
            else current = max(desired, current - step);

            mapping.interpolated_source_scale_for_this_output_index[output] = current;
        }
    }
}

// Whether the decode worker is running.
decoder_ready := false;

// Signalled when a page is added to `decode_queue`.
decoder_wakeup: Semaphore;

// The decode worker.
decoder_worker: Thread;

// Closes the decoder's Vorbis stream.
free_vorbis_state :: (decoder: *Cached_Decoder) {
    ogg := cast(*Cached_Ogg_Decoder) decoder;
    if ogg.vorbis_file {
        V.stb_vorbis_close(ogg.vorbis_file);
        ogg.vorbis_file = null;
    }
}

// Looks for a decoded page that holds frame `play_cursor`.
//
// Returns `found`, the page's first frame, the frame after its last decoded one, and its sample data
// (16-bit interleaved). Pages still waiting to be decoded are skipped.
page_holding_cursor :: (using decoder: *Cached_Decoder, play_cursor: s64) -> (found: bool, start_address: s64, end_address: s64, data: *void) {
    for page: pages {
        if page_work_pending(page) continue;
        if play_cursor >= page.start_address && play_cursor < page.start_address + page.num_samples_contained && page.data
            return true, page.start_address, page.start_address + page.num_samples_contained, page.data;
    }

    return false, 0, 0, null;
}

// Reads the length in frames, channel count and sampling rate (Hz) of an Ogg Vorbis file in memory.
//
// Returns zeros when the data is too short or large, will not open, or has more than
// `MAX_CHANNELS_PER_SOUND` channels or a zero rate.
probe_compressed_format :: (s: string) -> (num_samples: s64, num_channels: s64, sampling_rate: s64) {
    if s.count < 4 || s.count > 0x7fffffff return 0, 0, 0;

    error: s32;
    file := V.stb_vorbis_open_memory(s.data, cast(s32) s.count, *error, null);

    if !file return 0, 0, 0;

    defer V.stb_vorbis_close(file);
    info := V.stb_vorbis_get_info(file);
    if info.channels <= 0 || info.channels > MAX_CHANNELS_PER_SOUND || info.sample_rate == 0 return 0, 0, 0;

    length := V.stb_vorbis_stream_length_in_samples(file);

    return length, info.channels, info.sample_rate;
}

// The loudness a stream should have for the listener's position, from the master volume, the stream's own scales and distance.
wanted_gain_perceptual :: (stream: *Sound_Stream, position: Vector3) -> float {
    if !stream || !stream.sound_data return 0;

    volume := master_volume * stream.universe_volume_scale * stream.user_volume_scale * stream.sound_data.volume_scale;

    if stream.user_flags & .SPATIALIZED {
        distance := length(stream.position - position);
        if distance >= stream.outer_radius return 0;
        if distance > stream.inner_radius && stream.outer_radius > stream.inner_radius
            volume *= (stream.outer_radius - distance) / (stream.outer_radius - stream.inner_radius);
    }

    return volume;
}

// Splits a frame position into the frame index below it and the fraction past that frame, 0 up to 1.
//
// Stops the program for a position that is not finite or does not fit an index.
split_frame_position :: (source_cursor: float64) -> icursor: s64, remainder: float64 {
    assert(is_finite(source_cursor));
    integral := floor(source_cursor);

    assert(integral >= -9223372036854775808.0 && integral < 9223372036854775808.0);
    index := cast(s64) integral;

    return index, source_cursor - integral;
}

// Returns the unit direction of `position` in the listener's horizontal plane: x ahead, y to the left.
//
// Returns (1, 0), straight ahead, when no listener is set or the stream is not `.SPATIALIZED`. A position
// directly above or below the listener has no horizontal direction and gives (0, 0), which pans to the center.
plane_direction :: (stream: *Sound_Stream, position: Vector3) -> Vector2 {
    if !listener_ready || !(stream.user_flags & .SPATIALIZED) return .{ 1, 0 };

    local := rotate(position - listener_position, conjugate(listener_orientation));
    magnitude := sqrt(local.x * local.x + local.y * local.y);

    if magnitude == 0 return .{ 0, 0 };

    return .{ local.x / magnitude, local.y / magnitude };
}

// Returns how near the stream is to the listener horizontally, from 0 to 1.
//
// It is 1 on top of the listener and falls to 0 at the smaller of `VERY_CLOSE` and three quarters of
// `inner_radius` (world units).
target_closeness :: (stream: *Sound_Stream) -> float {
    local := rotate(stream.position - listener_position, conjugate(listener_orientation));
    radius := min(VERY_CLOSE, stream.inner_radius * 0.75);
    if radius <= 0 return 0;
    return clamp(1 - sqrt(local.x * local.x + local.y * local.y) / radius, 0.0, 1.0);
}

// Writes the inverse of the 2x2 matrix `m` to `result`. Stops the program if the matrix is singular.
invert_matrix2 :: (using m: *Matrix2, result: *Matrix2) {
    determinant := cast(float64) _11 * _22 - cast(float64) _12 * _21;

    assert(determinant != 0, "singular audio panning matrix");
    inverse: Matrix2 = .{
        cast(float) (_22 / determinant), cast(float) (-_12 / determinant),
        cast(float) (-_21 / determinant), cast(float) (_11 / determinant)
    };

    result.* = inverse;
}

// Adds one source frame to the output frame `dest`, scaling each input channel by its current gain for
// every output channel. Clears `stream.silent_this_frame` when a contribution is non-zero.
mix_frame_into_outputs :: (stream: *Sound_Stream, source: *Audio_Source_Sample, dest: *Audio_Dest_Sample) #no_abc {
    assert(stream.num_channels > 0 && stream.num_channels <= MAX_CHANNELS_PER_SOUND);

    for input: 0..stream.num_channels - 1 {
        for output: 0..OUTPUT_CHANNELS_MAX - 1 {
            contribution := source.channels[input] * stream.input_scale_mappings[input].interpolated_source_scale_for_this_output_index[output];
            dest.channels[output] += contribution;
            if contribution != 0 stream.silent_this_frame = false;
        }
    }
}

// Converts a perceptual volume of 0 to 1 into a linear gain with `x` to the power 1 / (2 log10 2), about
// 1.66, so a perceptual 0.5 gives a gain of about 0.32 (-10 dB).
gain_from_perceptual :: (x: float) -> float {
    exponent := cast(float) (1.0 / (2.0 * log(cast(float64) 2) / log(cast(float64) 10)));
    return pow(x, exponent);
}

// Decodes the blocks at `page.start_address` into `page`'s buffer and sets its end address and sample count.
//
// `page.start_address` is a frame index and must be a multiple of the sound's samples per block. The count
// is clipped to the end of the sound. Stops the program if the page lies outside whole compressed blocks
// or the decoder makes no progress.
refresh_adpcm_page :: (using decoder: *Cached_Decoder, page: *Cached_Decoder_Page) {
    // Factory validation already checked every block header. Borrowed source
    // bytes must stay stable; per-page work validates only this page's bounds.
    assert(sound_data && sound_data.nBlockAlign > 0 && sound_data.wSamplesPerBlock > 0);
    assert(page.owner == decoder && page.start_address >= 0 && page.start_address < uncompressed_length_in_samples && page.start_address % sound_data.wSamplesPerBlock == 0);
    offset := page.start_address / sound_data.wSamplesPerBlock * sound_data.nBlockAlign;
    payload := adpcm_payload(sound_data);
    bytes := min(payload.count - offset, cast(s64) sound_data.nBlockAlign * ADPCM_BLOCKS_PER_PAGE);

    if offset < 0 || bytes <= 0 || bytes % sound_data.nBlockAlign != 0 audio_fatal("ADPCM page lies outside complete compressed blocks");

    input: [] u8 = .{ bytes, payload.data + offset };
    output: [] u8 = .{ page.buffer_length_in_bytes, cast(*u8) page.data };
    info: A.Adpcm_Info = .{ cast(s32) num_channels, sound_data.nBlockAlign, sound_data.wSamplesPerBlock };
    decoded := A.IMA_ADPCM_decode(info, input, output);

    if decoded <= 0 audio_fatal("ADPCM page decoder made no progress");

    page.num_samples_contained = min(cast(s64) decoded / (num_channels * 2), uncompressed_length_in_samples - page.start_address);
    page.end_address = page.start_address + page.num_samples_contained;
}

// Seeks to `_page.start_address` (a frame) and decodes one page of 16-bit samples into it.
//
// The page is clipped to the end of the sound. Stops the program if the stream cannot be opened or
// sought, or ends before its declared length.
refresh_vorbis_page :: (using decoder: *Cached_Decoder, _page: *Cached_Decoder_Page) {
    ogg := cast(*Cached_Ogg_Decoder) decoder;

    assert(_page.owner == decoder && _page.start_address >= 0 && _page.start_address < uncompressed_length_in_samples);
    opened := start_vorbis_file(ogg);
    if !opened audio_fatal("Vorbis decoder could not open its stream");

    assert(_page.start_address <= 0xffffffff);
    sought := V.stb_vorbis_seek(ogg.vorbis_file, cast(u32) _page.start_address);
    if sought == 0 audio_fatal("Vorbis page seek failed");

    frames := min(page_size_in_samples, uncompressed_length_in_samples - _page.start_address);
    decoded: s64;

    while decoded < frames {
        count := V.stb_vorbis_get_samples_short_interleaved(ogg.vorbis_file, cast(s32) num_channels, (cast(*s16) _page.data) + decoded * num_channels, cast(s32) ((frames - decoded) * num_channels));
        if count <= 0 audio_fatal("Vorbis page ended before its declared sample length");
        decoded += count;
    }

    _page.num_samples_contained = decoded;
    _page.end_address = _page.start_address + decoded;
}

// Reads the frame at `source_cursor` from `samples` into `samples_return`, one float per channel in -1 to 1.
//
// Interpolates linearly between the frame at the cursor and the next one. `samples` holds the page that
// begins at frame `page_start`; the cursor must lie in `page_start` up to `page_end` (frames).
frame_channel_count :: (stream: *Sound_Stream, samples: *s16, page_start: s64, page_end: s64, source_cursor: float64, samples_return: [] float, no_overflow: bool) #no_abc {
    assert(stream && samples && page_end > page_start);
    assert(samples_return.count >= stream.num_channels);
    index, remainder := split_frame_position(source_cursor);

    assert(index >= page_start && index < page_end);
    next := min(index + 1, page_end - 1);

    for channel: 0..stream.num_channels - 1 {
        a := cast(float) read_pcm_sample(samples, (index - page_start) * stream.num_channels + channel) / 32768.0;
        b := cast(float) read_pcm_sample(samples, (next - page_start) * stream.num_channels + channel) / 32768.0;
        samples_return[channel] = a + (b - a) * cast(float) remainder;
    }
}

// The buffer the player sums all streams into before it writes the output.
mix_sum_buffer: [48000] Audio_Dest_Sample;

// Adds gains for a music stream of one or two channels on an output of more than two: front speakers,
// centre and subwoofer carry it, and the other speakers get half of `gain_scale`.
//
// A stereo stream's channels stay on their own side. Stereo output uses
// [update_panning_helper_for_locked_output].
pan_multichannel_helper :: (stream: *Sound_Stream, gain_scale: float) {
    assert(stream.num_channels == 1 || stream.num_channels == 2);
    channels := output_channel_count();
    if channels == 2 {
        update_panning_helper_for_locked_output(stream, gain_scale);
        return;
    }

    for input: 0..stream.num_channels - 1 {
        mapping := *stream.input_scale_mappings[input];
        front := gain_scale;
        center := 0.7 * gain_scale;

        if stream.num_channels == 1 {
            front = 0.8 * gain_scale;
            center = gain_scale;
        }

        mapping.source_scale_for_this_output_index[2] += center;
        mapping.source_scale_for_this_output_index[3] += center;

        for output: 0..channels - 1 {
            if output == 2 || output == 3 continue;

            left := output % 2 == 0;
            if stream.num_channels == 2 && ((input == 0) != left) continue;

            amount := 0.5 * gain_scale;
            if output < 2 amount = front;

            mapping.source_scale_for_this_output_index[output] += amount;
        }
    }
}

// The direction of each `Source_Direction`.
vbap_source_axes: [NUM_SOURCE_DIRECTIONS] Vector2;

// The direction of each output channel's speaker.
vbap_speaker_axes: [OUTPUT_CHANNEL_CAP] Vector2;

// How many frames each fill of the Windows output buffer holds.
#if OS == .WINDOWS MIX_BLOCK_FRAMES :: 24000;

#if OS == .WINDOWS {
    // Returns the bytes queued in the output but not yet played, and the least that should stay queued.
    //
    // Both counts are in bytes of 16-bit interleaved samples. Returns 0 queued bytes when the device is lost.
    output_buffered_bytes :: () -> (currently_buffered: s64, minimum_prebuffered: s64) {
        return count_output_bytes();
    }
} else #if OS == .MACOS {
    // Returns the bytes queued in the output but not yet played, and the least that should stay queued.
    //
    // Both counts are in bytes of 16-bit interleaved samples. Returns 0 queued bytes when the device is lost.
    output_buffered_bytes :: () -> (currently_buffered: s64, minimum_prebuffered_bytes: s64) {
        return count_output_bytes();
    }
} else #if OS == .LINUX {
    // Returns the bytes queued in the output but not yet played, and the least that should stay queued.
    //
    // Both counts are in bytes of 16-bit interleaved samples. Returns 0 queued bytes when the device is lost.
    output_buffered_bytes :: () -> (buffered_bytes: s64, minimum_prebuffered_bytes: s64) {
        return count_output_bytes();
    }
}
