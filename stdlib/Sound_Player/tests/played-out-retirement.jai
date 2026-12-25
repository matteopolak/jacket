// A stream that has played past either end of its sound leaves the player.
// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
#import "Basic";
#import "Sound_Player";

main :: () {
    config: Sound_Player_Config;
    config.update_from_a_thread = false;
    set_master_volume(0);

    if !sound_player_init(config) {
        sound_player_shutdown();
        print("native-device-unavailable\nok\n");
        return;
    }

    print("native-device-opened\n");
    samples: [8] s16;
    data: Sound_Data;
    data.loaded = true;
    data.type = .LINEAR_SAMPLE_ARRAY;
    data.samples = samples.data;
    data.sampling_rate = cast(u32) get_audio_sampling_rate();
    data.nsamples_times_nchannels = samples.count;

    // -1 means the whole sound.
    whole := make_stream(*data);
    whole.entity_id = 1;
    whole.repeat_end_position = -1;
    start_playing(whole);

    backward := make_stream(*data);
    backward.entity_id = 2;
    backward.rate_scale = -1;
    backward.play_cursor = samples.count - 1;
    start_playing(backward);

    output: [256] u8;

    for 1..4 {
        fill_sample_buffer(.{ output.count, output.data });
        update(0.016);
    }

    assert(find(1, 0) == null, "a stream past the end of its whole sound is freed");
    assert(find(2, 0) == null, "a backward stream past the start is freed");
    sound_player_shutdown();
    print("ok\n");
}

// Ours: when the player frees a stream and how it starts one

//= stdout
//| native-device-opened
//| ok
//= stdout
//| native-device-unavailable
//| ok
//= stderr
