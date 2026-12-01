// accumulate_stream returns true once a non-repeating stream has played past its end, so the mixer
// knows to retire it.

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

    first := accumulate_stream(*stream, output, 2); // frames 0 and 1: two more to play
    second := accumulate_stream(*stream, output, 2); // frames 2 and 3: the end

    print("after 2 of 4 frames: % (want false)\n", first);
    print("after 4 of 4 frames: % (want true)\n", second);
    assert(!first);
    assert(second);
    print("ok\n");
}
