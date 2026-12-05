// A mono source pans toward the side it is on whether it is in front of or behind the listener: sources at
// {5, 5, 0} and {-5, 5, 0} are both on the left, so both are louder in the left ear.

#import "Basic";
#import "Math";
#import "Sound_Player";

gains_for :: (position: Vector3) -> left: float, right: float {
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
    update_listener(.{}, .{ 0, 0, 0, 1 });
    start_playing(stream);
    post_entity_update(0.01);
    left := stream.input_scale_mappings[0].source_scale_for_this_output_index[0];
    right := stream.input_scale_mappings[0].source_scale_for_this_output_index[1];

    stop_all_sounds_abruptly(0);
    post_entity_update(0.01);

    return left, right;
}

main :: () {
    set_master_volume(1);

    if !sound_player_init(.{}) {
        sound_player_shutdown();
        print("native-device-unavailable\nok\n");
        return;
    }

    front_left, front_right := gains_for(.{ 5, 5, 0 });
    back_left, back_right := gains_for(.{ -5, 5, 0 });
    other_left, other_right := gains_for(.{ -5, -5, 0 });

    print("front, left side: % %\n", front_left, front_right);
    print("behind, left side: % %\n", back_left, back_right);
    print("behind, right side: % %\n", other_left, other_right);
    assert(front_left > front_right);
    assert(back_left > back_right);
    assert(other_right > other_left);
    sound_player_shutdown();
    print("ok\n");
}
