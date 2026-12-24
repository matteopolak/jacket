// The most a stream's current rate moves toward its desired rate for each mixed frame.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:30]
DELTA_RATE_MAX :: 18.0 * (1.0 / 40000.0);
// The most a stream's current rate falls toward its desired rate for each mixed frame.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:30]
DELTA_RATE_MIN :: -DELTA_RATE_MAX;

// Returns the bytes taken by `num_samples` frames of `stream`'s 16-bit interleaved audio.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:48:32]
samples_to_bytes :: (stream: *Sound_Stream, num_samples: s64) -> s64 {
    assert(stream && stream.num_channels > 0 && stream.num_channels <= MAX_CHANNELS_PER_SOUND);
    assert(num_samples >= 0 && num_samples <= 0x7fffffffffffffff / (stream.num_channels * 2));
    return num_samples * stream.num_channels * 2;
}

// Finds the decoded samples that hold frame `index` of `data` for `stream`.
//
// Returns `success` and fills `result` with the frame range and the sample memory, or leaves it empty and
// returns false when the index is outside the sound (or before its `repeat_end_position`), or a compressed
// sound has no decoded page there yet. For a sample array the range is the whole sound.
// Sources: [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:40:32]
get_buffer_bounds :: (stream: *Sound_Stream, data: *Sound_Data, index: s64, result: *Buffer_Bounds) -> success: bool, no_overflow: bool {
    result.* = .{};
    if !stream || !data || data.nchannels == 0 return false, false;

    length := data.nsamples_times_nchannels / data.nchannels;
    if stream.repeat_end_position >= 0 length = min(length, stream.repeat_end_position);
    if index < 0 || index >= length return false, false;

    if data.type != .LINEAR_SAMPLE_ARRAY {
        if !stream.decoder return false, false;

        found, start, end, memory := page_holding_cursor(stream.decoder, index);
        if !found return false, false;

        result.start = start;
        result.end = min(end, length);
        result.memory = memory;

        return true, true;
    }

    if !data.samples return false, false;

    result.start = 0;
    result.end = length;
    result.memory = data.samples;

    return true, true;
}

// Moves a repeating stream's play cursor back into its loop once it has passed the loop's end.
//
// The loop runs from `repeat_start_position` up to `repeat_end_position` (frames), or the end of the
// sound when that is negative. Does nothing for streams that are not `.REPEATING`.
// Sources: [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:35:28], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:06:23], [@jblow-2015-09-23-adding-sound-sample-game, 0:06:35]
maybe_wrap_play_cursor :: (stream: *Sound_Stream) {
    if !(stream.user_flags & .REPEATING) || !stream.sound_data return;

    data := stream.sound_data;
    if data.nchannels == 0 return;

    end := data.nsamples_times_nchannels / data.nchannels;
    if stream.repeat_end_position >= 0 end = min(end, stream.repeat_end_position);

    start := max(cast(s64) 0, stream.repeat_start_position);
    if end <= start || stream.play_cursor < cast(float64) end return;

    stream.play_cursor = start + fmod(stream.play_cursor - start, cast(float64) (end - start));
}

// Mixes frames of one decoded page into `accumulator`, advancing the cursor by the stream's rate each frame.
//
// Stops after `num_samples` frames or when the cursor leaves `page_start` up to `page_end` (frames).
// Returns the new cursor and the number of frames written. The rate moves toward `desired_rate` by at
// most `DELTA_RATE_MAX` per frame.
// Sources: [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:35:28]
accumulate_buffer_f :: (accumulator: *Audio_Dest_Sample, num_samples: s64, source_cursor: float64, page: *void, page_start: s64, page_end: s64, stream: *Sound_Stream, no_overflow: bool) -> (cursor: float64, samples_written: s64) {
    assert(num_samples >= 0);
    cursor := source_cursor;
    written: s64;

    while written < num_samples && cursor >= cast(float64) page_start && cursor < cast(float64) page_end {
        sample: Audio_Source_Sample;

        frame_channel_count(stream, cast(*s16) page, page_start, page_end, cursor, sample.channels, no_overflow);
        settle_gains(stream);
        mix_frame_into_outputs(stream, *sample, accumulator + written);
        stream.current_rate += clamp(stream.desired_rate - stream.current_rate, DELTA_RATE_MIN, DELTA_RATE_MAX);
        assert(is_finite(stream.current_rate));
        cursor += stream.current_rate;
        written += 1;
    }

    return cursor, written;
}

// Mixes `num_samples` frames of `stream` into the start of `accumulator`, advancing its play cursor.
//
// Skips streams that wait for their first decoder pages and paused ones. Leading silence is consumed
// first. A frame whose page is missing, or whose cursor lies outside the sound, advances the cursor
// without adding sound.
//
// Returns `true` when a non-repeating stream has played past its end: its cursor is at or beyond the end moving
// forward, or before the start moving backward. Returns `false` while it has more to play, for repeating streams, and
// when nothing was mixed (no data, waiting for decoder pages, paused, or an empty repeat interval).
//
// ```
// if accumulate_stream(stream, accumulator, frames) stream.internal_flags |= .FADING_OUT;
// ```
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:47:31]
accumulate_stream :: (stream: *Sound_Stream, accumulator: [] Audio_Dest_Sample, num_samples: s64) -> bool {
    assert(num_samples >= 0 && num_samples <= accumulator.count);
    if !stream || !stream.sound_data return false;
    if stream.internal_flags & .WAITING_FOR_INITIAL_DECODER_PAGES return false;

    stream.silent_this_frame = true;
    if stream.user_flags & .PAUSED_DUE_TO_MENU {
        stream.user_flags |= .WAS_PAUSED_DUE_TO_MENU;
        return false;
    }

    if stream.user_flags & .WAS_PAUSED_DUE_TO_MENU {
        stream.current_rate = stream.desired_rate;
        stream.user_flags &= ~ .WAS_PAUSED_DUE_TO_MENU;
    }

    assert(is_finite(stream.current_rate) && is_finite(stream.desired_rate));
    data := stream.sound_data;
    if data.nchannels == 0 return false;

    end := stream_end_frame(stream);
    if (stream.user_flags & .REPEATING) && end <= max(cast(s64) 0, stream.repeat_start_position) return false;

    written: s64;
    missing_page := false;

    while written < num_samples {
        if stream.silent_samples_at_start_of_play > 0 {
            count := min(num_samples - written, stream.silent_samples_at_start_of_play);

            written += count;
            stream.silent_samples_at_start_of_play -= count;
            stream.samples_streamed_since_entity_update += count;
            continue;
        }

        maybe_wrap_play_cursor(stream);

        if missing_page || stream.play_cursor < 0 || stream.play_cursor >= cast(float64) end {
            settle_gains(stream);
            stream.current_rate += clamp(stream.desired_rate - stream.current_rate, DELTA_RATE_MIN, DELTA_RATE_MAX);
            stream.play_cursor += stream.current_rate;
            stream.samples_streamed_since_entity_update += 1;
            written += 1;
            continue;
        }

        bounds: Buffer_Bounds;
        found, safe := get_buffer_bounds(stream, data, cast(s64) stream.play_cursor, *bounds);

        if !found {
            // A missing page silences the remainder of this accumulation call.
            // Do not repeatedly contend on the decode queue for every frame.
            missing_page = true;
            continue;
        }

        cursor, count := accumulate_buffer_f(accumulator.data + written, num_samples - written, stream.play_cursor, bounds.memory, bounds.start, min(bounds.end, end), stream, safe);

        stream.play_cursor = cursor;
        written += count;
        stream.samples_streamed_since_entity_update += count;
        if count == 0 break;
    }

    return stream_played_out(stream, end);
}

#scope_module
// The frame the stream stops or loops at: the end of the sound, or `repeat_end_position` if that is sooner.
stream_end_frame :: (stream: *Sound_Stream) -> s64 {
    data := stream.sound_data;
    if data.nchannels == 0 return 0;

    end := data.nsamples_times_nchannels / data.nchannels;
    if stream.repeat_end_position >= 0 end = min(end, stream.repeat_end_position);

    return end;
}

stream_played_out :: (stream: *Sound_Stream, end: s64) -> bool {
    if stream.user_flags & .REPEATING return false;
    if stream.current_rate < 0 return stream.play_cursor < 0;

    return stream.play_cursor >= cast(float64) end;
}

read_pcm_sample :: inline (samples: *s16, index: s64) -> s16 {
    bytes := (cast(*u8) samples) + index * 2;
    low := cast(u32) bytes[0];
    high := cast(u32) bytes[1];
    bits := low | (high << 8);

    return cast,no_check(s16) cast,trunc(u16) bits;
}

fmod :: (x: float64, y: float64) -> float64 {
    return x - floor(x / y) * y;
}

#import "Basic";
#import "Math";
