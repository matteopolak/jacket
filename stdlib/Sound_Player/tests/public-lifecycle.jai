// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
// Starting and stopping the player through its public calls, and one producer turn refilling the output.
#import "Basic";
#import "Sound_Player";

main :: () {
    for device: get_devices() assert(device.name.count > 0);

    // A fill-ahead of zero cannot be opened: init says so and the player stays down, shutdown included.
    refused: Sound_Player_Config;
    refused.update_from_a_thread = false;
    refused.seconds_to_fill_ahead = 0;

    assert(!sound_player_init(refused));
    assert(get_audio_sampling_rate() == 0);
    sound_player_shutdown();
    assert(get_audio_sampling_rate() == 0);

    config: Sound_Player_Config;
    config.update_from_a_thread = false;
    config.audible_when_window_is_not_in_focus = true;
    config.seconds_to_fill_ahead = 0.2;
    set_master_volume(0);

    if !sound_player_init(config) {
        sound_player_shutdown();
        print("native-device-unavailable\nok\n");
        return;
    }

    print("native-device-opened\n");
    assert(get_audio_sampling_rate() > 0);
    silence := s16.[0];
    data := Sound_Data.{ loaded = true, type = .LINEAR_SAMPLE_ARRAY, samples = silence.data, nsamples_times_nchannels = silence.count };
    stream := make_stream(*data);

    assert(stream != null);
    set_repeating(stream, true);
    start_playing(stream);

    // One producer turn mixes into the output; a second player run after shutdown starts clean.
    for 1..100 {
        update_from_async_thread(false);
        if stream.samples_streamed_since_entity_update > 0 break;
        sleep_milliseconds(20);
    }

    assert(stream.samples_streamed_since_entity_update > 0);
    sound_player_shutdown();
    assert(get_audio_sampling_rate() == 0);
    assert(sound_player_init(config));
    sound_player_shutdown();
    print("ok\n");
}

// Cites: [@dbechrd/jai-simpler, audio.jai:19], [@jdiaz97/bombjai, src/core/main.jai:139], [@mohankumargupta/shortcuts, shortcuts.jai:99]
//= stdout
//| native-device-opened
//| ok
//= stdout
//| native-device-unavailable
//| ok
//= stderr
