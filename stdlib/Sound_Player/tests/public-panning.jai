// test: only(.LINUX,.MACOS)
// Panning and repeat flags through the public calls: a stream's per-channel gains after `post_entity_update`.
#import "Basic";
#import "Math";
#import "Sound_Player";

near :: (a: float, b: float) -> bool {
    return abs(a - b) < 0.0001;
}

pan_for :: (position: Vector3, orientation: Quaternion) -> left: float, right: float {
    samples: [4096] s16;
    data: Sound_Data;
    data.loaded = true;
    data.type = .LINEAR_SAMPLE_ARRAY;
    data.samples = samples.data;
    data.sampling_rate = cast(u32) get_audio_sampling_rate();
    data.nsamples_times_nchannels = samples.count;
    stream := make_stream(*data);

    stream.user_flags |= .SPATIALIZED;
    stream.position = position;
    update_listener(.{}, orientation);
    start_playing(stream);
    post_entity_update(0.01);
    left := stream.input_scale_mappings[0].source_scale_for_this_output_index[0];
    right := stream.input_scale_mappings[0].source_scale_for_this_output_index[1];

    stop_all_sounds_abruptly(0);
    post_entity_update(0.01);

    return left, right;
}

main :: () {
    config: Sound_Player_Config;

    set_master_volume(1);

    if !sound_player_init(config) {
        sound_player_shutdown();
        print("native-device-unavailable\nok\n");
        return;
    }

    // Repeating sets the loop end to the sound's length; turning it off keeps the end but clears the flag.
    data: Sound_Data;
    data.nsamples_times_nchannels = 40;
    data.nchannels = 2;
    stream: Sound_Stream;
    stream.sound_data = *data;
    set_repeating(*stream, true);
    assert(stream.repeat_end_position == 20 && (stream.user_flags & .REPEATING));
    set_repeating(*stream, false);
    assert(stream.repeat_end_position == 20 && !(stream.user_flags & .REPEATING));

    // A source straight above the listener has no horizontal direction: its gains are finite and equal.
    left, right := pan_for(.{ 0, 0, 5 }, .{ 0, 0, 0, 1 });

    assert(is_finite(left) && is_finite(right) && left > 0 && near(left, right));

    // A source to one side is louder in that ear, the mirrored source swaps the ears, and at the same
    // distance every direction has the same total power.
    left, right = pan_for(.{ 0, 5, 0 }, .{ 0, 0, 0, 1 });
    assert(left > right && right > 0);
    mirrored_left, mirrored_right := pan_for(.{ 0, -5, 0 }, .{ 0, 0, 0, 1 });

    assert(near(left, mirrored_right) && near(right, mirrored_left));
    ahead_left, ahead_right := pan_for(.{ 5, 0, 0 }, .{ 0, 0, 0, 1 });

    assert(near(ahead_left, ahead_right));
    assert(near(left * left + right * right, ahead_left * ahead_left + ahead_right * ahead_right));

    // The master volume is perceptual: half is a tenth of the power, and it can go above one.
    set_master_volume(0.5);
    half_left, half_right := pan_for(.{ 0, 5, 0 }, .{ 0, 0, 0, 1 });

    assert(abs(half_left / left - sqrt(0.1)) < 0.0001 && abs(half_right / right - sqrt(0.1)) < 0.0001);
    set_master_volume(0);
    quiet_left, quiet_right := pan_for(.{ 0, 5, 0 }, .{ 0, 0, 0, 1 });

    assert(quiet_left == 0 && quiet_right == 0);
    set_master_volume(1);

    // Turning the listener half way round swaps the ears.
    turned_left, turned_right := pan_for(.{ 0, 5, 0 }, .{ 0, 0, 1, 0 });

    assert(near(turned_left, right) && near(turned_right, left));
    channel, success := source_dir_to_target_dir(.SUBWOOFER_CENTER_FORWARD);

    assert(success && channel == .SUBWOOFER);
    channel, success = source_dir_to_target_dir(.MONO);
    assert(success && channel == .CENTER);
    sound_player_shutdown();
    print("ok\n");
}
