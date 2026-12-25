// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
// Ours: an Ogg file whose last page says it is longer than its packets ends its stream where they end, with one report
#import "Basic";
#import "Sound_Player";

released: int;
reports: int;

release :: (stream: *Sound_Stream, data: *Sound_Data) {
    released += 1;
}

count_reports :: (text: string, data: *void, info: Log_Info) {
    if info.common_flags & .ERROR {
        print("%\n", text);
        reports += 1;
    }
}

// Rewrites the last page's granule position, the sound's length in frames, and the page's checksum with it.
claim_length :: (bytes: [] u8, frames: u64) {
    page := -1;

    for 0..bytes.count - 4 if bytes[it] == #char "O" && bytes[it + 1] == #char "g" && bytes[it + 2] == #char "g" && bytes[it + 3] == #char "S" page = it;

    assert(page >= 0);
    for 0..7 bytes[page + 6 + it] = cast,trunc(u8) (frames >> (8 * it));
    for 0..3 bytes[page + 22 + it] = 0;

    crc: u32;

    for page..bytes.count - 1 {
        crc ^= (cast(u32) bytes[it]) << 24;

        for 1..8 {
            high := crc & 0x80000000;
            crc <<= 1;
            if high crc ^= 0x04c11db7;
        }
    }

    for 0..3 bytes[page + 22 + it] = cast,trunc(u8) (crc >> (8 * it));
}

main :: () {
    config: Sound_Player_Config;
    config.update_from_a_thread = false;
    config.release_asset = release;

    if !sound_player_init(config) {
        sound_player_shutdown();
        print("native-device-unavailable\nok\n");
        return;
    }

    set_master_volume(0);
    data := load_audio_file("fixtures/tone.ogg");

    claim_length(cast([] u8) data.buffer, 100000);

    new_context := context;
    new_context.logger = count_reports;

    push_context new_context {
        stream := make_stream(*data);

        assert(stream && data.nsamples_times_nchannels == 200000);
        start_playing(stream);
        output: [128 * 8] s16;
        properties := backend_init(config);

        for 0..3999 {
            update();
            fill_sample_buffer(.{ 128 * properties.num_channels * 2, cast(*u8) output.data });
            if released break;
            sleep_milliseconds(1);
        }
    }

    assert(released == 1, "the stream did not end");
    sound_player_shutdown();
    free(data.buffer);
    print("ok\n");
}

//= stdout
//| Sound_Player: this Ogg sound is damaged; its stream ends at frame 5120
//| ok
//= stdout
//| native-device-unavailable
//| ok
