// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
// `accumulate_stream` returns true once a non-repeating stream has played past its end.
#import "Basic";
#import "Sound_Player";

main :: () {
    pcm := s16.[8192, 16384, -8192, -16384];
    data: Sound_Data;
    data.type = .LINEAR_SAMPLE_ARRAY;
    data.nchannels = 1;
    data.nsamples_times_nchannels = pcm.count;
    data.samples = pcm.data;
    stream: Sound_Stream;
    stream.sound_data = *data;
    stream.num_channels = 1;
    stream.input_scale_mappings[0].interpolated_source_scale_for_this_output_index[0] = 1;
    stream.input_scale_mappings[0].source_scale_for_this_output_index[0] = 1;
    output: [8] Audio_Dest_Sample;

    // Forward: more to play, then the end.
    assert(!accumulate_stream(*stream, output, 2) && stream.play_cursor == 2);
    assert(accumulate_stream(*stream, output, 2) && stream.play_cursor == 4);
    assert(accumulate_stream(*stream, output, 2), "past the end stays played out");

    // Leading silence before frame zero is not the end.
    stream.play_cursor = -3;
    assert(!accumulate_stream(*stream, output, 2) && stream.play_cursor == -1);

    // Backward: played out once the cursor passes the start.
    stream.play_cursor = 2;
    stream.current_rate = -1;
    stream.desired_rate = -1;
    assert(!accumulate_stream(*stream, output, 2) && stream.play_cursor == 0);
    assert(accumulate_stream(*stream, output, 1) && stream.play_cursor == -1);

    // A repeating stream never ends.
    stream.current_rate = 1;
    stream.desired_rate = 1;
    stream.play_cursor = 0;
    stream.user_flags |= .REPEATING;
    stream.repeat_start_position = 0;
    stream.repeat_end_position = 4;
    assert(!accumulate_stream(*stream, output, 8));

    // Nothing mixed: paused.
    stream.user_flags = .PAUSED_DUE_TO_MENU;
    stream.play_cursor = 4;
    assert(!accumulate_stream(*stream, output, 2));
    print("ok\n");
}

// Cites: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:47:31], [@jdiaz97/bombjai, game.jai:30], [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:50:24]
//= stdout
//| ok
