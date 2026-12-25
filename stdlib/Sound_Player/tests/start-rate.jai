// A stream starts at the rate set on it before `start_playing`, without gliding there from 1.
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

    stream := make_stream(*data);
    stream.rate_scale = 0.25;
    start_playing(stream);
    assert(stream.current_rate == 0.25, "the first frame plays at the requested rate");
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
