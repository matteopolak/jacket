// IMA ADPCM blocks of every valid shape (1 to ADPCM_CHANNELS_MAX channels, a block size that agrees
// with its samples, room for padding) and arbitrary bytes: the decoder writes exactly the whole
// blocks that are in the input and fit the output, nothing past them, and the same samples as a
// plain one-channel-at-a-time decode of the IMA algorithm over the module's step and index tables.
fuzz_adpcm_blocks :: (r: *Rng) {
    channels := cast(s32) (1 + below(r, Target.ADPCM_CHANNELS_MAX));
    groups := cast(s32) below(r, 6);
    padding := cast(s32) (4 * below(r, 3));
    info := Target.Adpcm_Info.{ nChannels = channels, nBlockAlign = channels * 4 * (1 + groups) + padding, wSamplesPerBlock = 1 + 8 * groups };
    input := cast([] u8) gen(r, string);
    if chance(r, 2) {
        // Whole blocks more often than random lengths give them.
        more := NewArray(info.nBlockAlign * (1 + below(r, 3)) + below(r, 3), u8,, temp);
        for *more it.* = gen(r, u8);
        input = more;
    }

    frame_bytes := channels * 2;
    block_bytes := info.wSamplesPerBlock * frame_bytes;
    dest := NewArray(frame_bytes * below(r, 3 * info.wSamplesPerBlock + 2), u8,, temp);
    for *dest it.* = 0xa5;

    written := Target.IMA_ADPCM_decode(info, input, dest);
    blocks := min(input.count / info.nBlockAlign, dest.count / block_bytes);

    assert(written == blocks * block_bytes, "every whole block that fits is decoded, and no more");
    for written..dest.count - 1 assert(dest[it] == 0xa5, "nothing past the decoded blocks is written");

    for block: 0..blocks - 1 {
        for c: 0..channels - 1 {
            at := block * info.nBlockAlign + c * 4;
            state: Adpcm_Reference;
            state.sample = cast(s32) cast,no_check(s16) ((cast(u16) input[at]) | ((cast(u16) input[at + 1]) << 8));
            state.index = cast,trunc(s8) input[at + 2];
            assert(adpcm_sample(dest, block * block_bytes, frame_bytes, 0, c) == state.sample, "a block starts at its header's sample");

            frame := 1;
            for group: 0..groups - 1 {
                start := block * info.nBlockAlign + channels * 4 + (group * channels + c) * 4;
                for k: 0..3 {
                    byte := input[start + k];
                    low := adpcm_reference_nibble(*state, byte & 15);
                    assert(adpcm_sample(dest, block * block_bytes, frame_bytes, frame, c) == low, "a low nibble decodes in its place");
                    high := adpcm_reference_nibble(*state, byte >> 4);
                    assert(adpcm_sample(dest, block * block_bytes, frame_bytes, frame + 1, c) == high, "a high nibble decodes in its place");
                    frame += 2;
                }
            }
        }
    }
}

// The 16-bit sample of channel `c` in frame `frame` of the block decoded at `base`.
adpcm_sample :: (dest: [] u8, base: s64, frame_bytes: s64, frame: s64, c: s64) -> s32 {
    at := base + frame * frame_bytes + c * 2;
    return cast(s32) cast,no_check(s16) ((cast(u16) dest[at]) | ((cast(u16) dest[at + 1]) << 8));
}

// One channel of the IMA ADPCM algorithm, kept apart from the module's own state.
Adpcm_Reference :: struct {
    sample: s32;
    index: s8;
}

adpcm_reference_nibble :: (state: *Adpcm_Reference, code: u8) -> s32 {
    index := clamp(cast(s64) state.index, 0, 88);
    step := Target.step_table[index];
    delta := step >> 3;

    if code & 1 delta += step >> 2;
    if code & 2 delta += step >> 1;
    if code & 4 delta += step;
    sample := cast(s64) state.sample + ifx code & 8 then -delta else delta;

    state.sample = cast(s32) clamp(sample, -32768, 32767);
    state.index = cast(s8) (index + Target.index_table[code]);

    return state.sample;
}
