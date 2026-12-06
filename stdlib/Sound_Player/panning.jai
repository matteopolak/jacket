// The default `inner_radius` of a stream.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:15:05], [@jblow-stream-2019-09-04-compiler-stuff, 2:00:09], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:05:32]
SOUND_INNER_RADIUS_DEFAULT: float32 : 10.0;
// The default `outer_radius` of a stream.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:50:24], [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:14:38], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:05:32]
SOUND_OUTER_RADIUS_DEFAULT: float32 : 150.0;
// The distance within which a source counts as very close to the listener when panning.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:05:38], [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:39:54]
VERY_CLOSE: float32 : 4.0;

// Sets the target gain of input channel `index` to zero for every output channel.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:56:35], [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:40:05], [@jblow-2015-09-23-adding-sound-sample-game, 0:06:28]
clear_scale_accumulation :: (stream: *Sound_Stream, index: s64) {
    assert(index >= 0 && index < MAX_CHANNELS_PER_SOUND);
    for *scale: stream.input_scale_mappings[index].source_scale_for_this_output_index scale.* = 0;
}

// Tells the player where the listener is, so sounds with a position can be panned and softened by distance.
//
// - camera_position: where the listener is.
// - camera_orientation: which way the listener faces.
//
// ```jai,no_run,skip_on(wasm)
// update_listener(.{ 0, 1.7, 0 }, .{ 0, 0, 0, 1 });
// ```
// Sources: [@jai-toolbox/engine, sound.jai:161], [@dbechrd/jai-simpler, audio.jai:35]
update_listener :: (camera_position: Vector3, camera_orientation: Quaternion) {
    lock_player();
    defer unlock_player();
    listener_position = camera_position;
    listener_orientation = camera_orientation;
    listener_ready = true;
}

// Adds gains for `plane_dir` to the two speakers of the output arc that fits it best (vector base
// amplitude panning), scaled to unit power then by `gain_scale`.
//
// Does nothing when the output has no arcs (stereo) or the direction matches none.
// Sources: [@jblow-stream-2021-03-24-making-gains, 3:44:16], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:56:45]
add_vbap_gain_for_direction :: (target: *Scale_Mapping, plane_dir: Vector2, gain_scale: float) {
    best_score := -FLOAT32_INFINITY;
    selected: *Vbap_Arc;
    selected_a: float;
    selected_b: float;

    for *arc: active_vbap_arcs {
        assert(cast(s64) arc.speaker1 < OUTPUT_CHANNELS_MAX && cast(s64) arc.speaker2 < OUTPUT_CHANNELS_MAX);
        first := vbap_speaker_axes[cast(s64) arc.speaker1];
        second := vbap_speaker_axes[cast(s64) arc.speaker2];
        matrix: Matrix2 = .{ first.x, second.x, first.y, second.y };

        invert_matrix2(*matrix, *arc.l_inverse);
        a := arc.l_inverse._11 * plane_dir.x + arc.l_inverse._12 * plane_dir.y;
        b := arc.l_inverse._21 * plane_dir.x + arc.l_inverse._22 * plane_dir.y;
        score := min(a, b);

        if !selected || score > best_score {
            best_score = score;
            selected = arc;
            selected_a = a;
            selected_b = b;
        }
    }

    if !selected return;

    a := max(selected_a, 0.0);
    b := max(selected_b, 0.0);
    power := sqrt(a * a + b * b);

    if power == 0 return;

    target.source_scale_for_this_output_index[cast(s64) selected.speaker1] += gain_scale * a / power;
    target.source_scale_for_this_output_index[cast(s64) selected.speaker2] += gain_scale * b / power;
}

// Returns whether `stream` keeps `index` silent: footsteps do not play from the rear speakers.
// Sources: [@jblow-stream-2021-03-24-making-gains, 3:44:16], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:56:45], [@jblow-2015-09-23-adding-sound-sample-game, 0:06:16]
skip_this_output_channel :: (index: Audio_Channel, stream: *Sound_Stream) -> bool {
    return (stream.user_flags & .IS_FOOTSTEP) != 0 && (index == .REAR_LEFT || index == .REAR_RIGHT);
}

// Adds gains for a mono source heard from `plane_dir` to every output channel of `target`.
//
// Stereo output uses [blend_target_from_mono]. Otherwise the direction is panned between the
// nearest speakers, and a stream near the listener spreads to all speakers but the subwoofer. The result
// is scaled to unit power, then by `gain_scale`.
// Sources: [@jblow-stream-2021-03-24-making-gains, 3:44:16], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:56:45], [@jblow-2015-09-23-adding-sound-sample-game, 0:06:09]
accum_scale_target_all_source_mono :: (stream: *Sound_Stream, plane_dir: Vector2, gain_scale: float, target: *Scale_Mapping) {
    if output_channel_count() == 2 {
        blend_target_from_mono(stream, plane_dir, gain_scale, target);
        return;
    }

    coefficients: Scale_Mapping;

    add_vbap_gain_for_direction(*coefficients, plane_dir, 1);
    closeness := target_closeness(stream);
    power: float;

    for output: 0..output_channel_count() - 1 {
        value := coefficients.source_scale_for_this_output_index[output];

        if output != cast(s64) Audio_Channel.SUBWOOFER {
            value *= 1 - closeness;
            if !skip_this_output_channel(cast(Audio_Channel) output, stream) value += closeness;
        }

        coefficients.source_scale_for_this_output_index[output] = value;
        power += value * value;
    }

    if power == 0 return;

    power = sqrt(power);
    for output: 0..output_channel_count() - 1
        target.source_scale_for_this_output_index[output] += coefficients.source_scale_for_this_output_index[output] * gain_scale / power;
}

// Adds gains for input channel `n` of a multichannel stream to every output channel, turning the
// direction by that channel's source direction. Stops the program if `n` is not a channel of the stream.
// Sources: [@jblow-stream-2021-03-24-making-gains, 3:44:16], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:47:46]
accum_scale_target_all_source_n :: (stream: *Sound_Stream, plane_dir: Vector2, n: s64, gain_scale: float) {
    assert(n >= 0 && n < stream.num_channels);
    direction := channel_plane_direction(stream, plane_dir, n);
    accum_scale_target_all_source_mono(stream, direction, gain_scale, *stream.input_scale_mappings[n]);
}

// Returns the output speaker that plays a source direction.
//
// `.EXTEND_LEFT` and `.EXTEND_RIGHT` use the extra side speakers only on an 8-channel output, and the rear
// speakers otherwise.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:06:46]
source_dir_to_target_dir :: (source_dir_index: Source_Direction) -> Audio_Channel, success := true {
    if source_dir_index == {
        case .MONO; return .CENTER, true;
        case .LEFT; return .FRONT_LEFT, true;
        case .FRONT_LEFT; return .FRONT_LEFT, true;
        case .RIGHT; return .FRONT_RIGHT, true;
        case .FRONT_RIGHT; return .FRONT_RIGHT, true;
        case .REAR_LEFT; return .REAR_LEFT, true;
        case .REAR_RIGHT; return .REAR_RIGHT, true;
        case .CENTER_FORWARD; return .CENTER, true;
        case .SUBWOOFER_CENTER_FORWARD; return .SUBWOOFER, true;
        case .EXTEND_LEFT;
            if output_channel_count() == 8 return .EXTEND_LEFT, true;

            return .REAR_LEFT, true;
        case .EXTEND_RIGHT;
            if output_channel_count() == 8 return .EXTEND_RIGHT, true;

            return .REAR_RIGHT, true;
    }

    assert(false, "unsupported source direction");

    return .CENTER, false;
}

// Adds gains that do not depend on the listener: each input channel goes to the speaker its source
// direction names.
//
// On stereo output a mono stream is split evenly, a stereo stream passes through, and other layouts go
// to the side their source direction points to.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:06:53]
update_panning_helper_for_locked_output :: (stream: *Sound_Stream, gain_scale: float) {
    channels := output_channel_count();

    for input: 0..stream.num_channels - 1 {
        mapping := *stream.input_scale_mappings[input];

        if channels == 2 {
            if stream.num_channels == 1 {
                mapping.source_scale_for_this_output_index[0] += 0.5 * gain_scale;
                mapping.source_scale_for_this_output_index[1] += 0.5 * gain_scale;
            } else if stream.num_channels == 2 {
                mapping.source_scale_for_this_output_index[input] += gain_scale;
            } else {
                direction := vbap_source_axes[cast(s64) stream.sound_data.source_directions[input]];
                output := 0;
                if direction.y < 0 output = 1;
                mapping.source_scale_for_this_output_index[output] += gain_scale;
            }
        } else {
            channel, success := source_dir_to_target_dir(stream.sound_data.source_directions[input]);
            if success mapping.source_scale_for_this_output_index[cast(s64) channel] += gain_scale;
        }
    }
}

// Adds the target gains of `stream`, scaled by `gain_scale`, choosing how it is panned.
//
// Music on more than two speakers, and streams without a position (no listener, not `.SPATIALIZED`,
// `.AMBIENT`, `.MUSIC` or the `.UI` category) get fixed gains. Others are panned by where they are
// relative to the listener, which is stored in `stream.last_plane_dir`.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:07:07]
update_panning_helper :: (stream: *Sound_Stream, gain_scale: float) {
    if (stream.user_flags & .MUSIC) && output_channel_count() > 2 {
        pan_multichannel_helper(stream, gain_scale);
        return;
    }

    locked := !listener_ready || !(stream.user_flags & .SPATIALIZED)
        || (stream.user_flags & .AMBIENT) != 0 || (stream.user_flags & .MUSIC) != 0 || stream.category == .UI;
    if locked {
        update_panning_helper_for_locked_output(stream, gain_scale);
        return;
    }

    plane := plane_direction(stream, stream.position);

    stream.last_plane_dir = plane;
    if stream.num_channels == 1 {
        accum_scale_target_all_source_mono(stream, plane, gain_scale, *stream.input_scale_mappings[0]);
    } else for input: 0..stream.num_channels - 1 {
        if output_channel_count() == 2 blend_target_from_multichannel(stream, plane, input, gain_scale);
        else accum_scale_target_all_source_n(stream, plane, input, gain_scale);
    }
}

// Sets the volume of everything the player plays, as a factor of the original: 1 is unchanged, 0 is silent.
// Sources: [@autols/autolib, audio.jai:31], [@tackwin/iceescape, src/win32_wgpu_platform.jai:317], [@kevinw/jai-shooter, src/main.jai:1462]
set_master_volume :: (value: float) {
    lock_player();
    defer unlock_player();
    master_volume = value;
}

// Recomputes `stream`'s loudness and per-channel gains for the listener's current position.
//
// Sets `max_gain`, `inaudible` and `debug_display_volume`, rebuilds the target gains, and sets how fast
// each current gain ramps toward its target: the whole range in 1/30 s, a gain being a factor of 0 to 1.
// The first update after the stream starts jumps to the target. Needs an initialized backend.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:22:02], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:06:23], [@jblow-2015-09-23-adding-sound-sample-game, 0:06:28]
update_panning :: (stream: *Sound_Stream) {
    lock_player();
    defer unlock_player();
    for i: 0..MAX_CHANNELS_PER_SOUND - 1 clear_scale_accumulation(stream, i);

    volume := wanted_gain_perceptual(stream, listener_position);

    stream.debug_display_volume = volume;
    stream.max_gain = gain_from_perceptual(volume);
    stream.inaudible = volume <= 0;
    update_panning_helper(stream, stream.max_gain);
    first := (stream.internal_flags & .FIRST_VOLUME_UPDATE) != 0;

    rate := output_sampling_rate();

    assert(rate > 0, "audio output sampling rate requires backend initialization");
    maximum_step := 1.0 / (30.0 * cast(float) rate);

    for *mapping: stream.input_scale_mappings {
        for output: 0..OUTPUT_CHANNELS_MAX - 1 {
            desired := mapping.source_scale_for_this_output_index[output];
            if first mapping.interpolated_source_scale_for_this_output_index[output] = desired;
            mapping.dvolume_dsample[output] = clamp(desired - mapping.interpolated_source_scale_for_this_output_index[output], -maximum_step, maximum_step);
        }
    }

    stream.internal_flags &= ~ .FIRST_VOLUME_UPDATE;
}

#scope_module
initialize_panning_vectors :: () {
    vbap_speaker_axes = .[
    .{ HALF_SQRT_2, HALF_SQRT_2 }, .{ HALF_SQRT_2, -HALF_SQRT_2 },
    .{ 1, 0 }, .{ 0, 0 }, .{ -HALF_SQRT_2, HALF_SQRT_2 },
    .{ -HALF_SQRT_2, -HALF_SQRT_2 }, .{ -0.9659258, 0.2588190 },
    .{ -0.9659258, -0.2588190 }
];
    vbap_source_axes = .[
    .{ 1, 0 }, .{ 0, 1 }, .{ 0, -1 },
    .{ HALF_SQRT_2, HALF_SQRT_2 }, .{ HALF_SQRT_2, -HALF_SQRT_2 },
    .{ -HALF_SQRT_2, HALF_SQRT_2 }, .{ -HALF_SQRT_2, -HALF_SQRT_2 },
    .{ 1, 0 }, .{ 1, 0 }, .{ -0.9659258, 0.2588190 }, .{ -0.9659258, -0.2588190 }
];
}

#scope_module
channel_plane_direction :: (stream: *Sound_Stream, plane: Vector2, input: s64) -> Vector2 {
    source := vbap_source_axes[cast(s64) stream.sound_data.source_directions[input]];
    return .{ plane.x * source.x - plane.y * source.y, plane.y * source.x + plane.x * source.y };
}

listener_ready := false;
listener_position: Vector3;
listener_orientation: Quaternion;
master_volume: float = 1.0;

#import "Basic";
#import "Math";
