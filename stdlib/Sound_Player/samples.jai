// The size in bytes of one frame of `mix_sum_buffer`.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:30]
accumulator_element_size :: size_of(Audio_Dest_Sample);

// Returns the channel-wise sum of `v0` and `v1` over the first `nchannels` channels; the rest are 0.
// Sources: [@awayofmusic/awayofmusic, thegame_data.jai:6929]
add :: (v0: *Sample_Frame, v1: *Sample_Frame, nchannels: s64) -> Sample_Frame {
    B.assert(v0 != null && v1 != null && nchannels >= 0 && nchannels <= MAX_CHANNELS_PER_SOUND, "audio sample input/channel range invalid");
    result: Sample_Frame;
    for 0..nchannels - 1 result.channels[it] = v0.channels[it] + v1.channels[it];
    return result;
}

// Reads four bytes of `data` from `base` as a little-endian 32-bit number, as used for file tags.
// Stops the program if fewer than four bytes remain.
// Sources: [@colinbellino/chess-jai, src/chess.jai:1315]
get_magic4 :: (data: string, base: s64) -> u32 {
    B.assert(base >= 0 && data.count >= 4 && base <= data.count - 4, "audio magic read outside input");
    a := cast(u32) data[base];
    b := cast(u32) data[base + 1];
    c := cast(u32) data[base + 2];
    d := cast(u32) data[base + 3];

    return a | (b << 8) | (c << 16) | (d << 24);
}

#scope_file
B :: #import "Basic";
#import "Math";
#import "Basic";
