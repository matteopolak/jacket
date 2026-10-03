// The decoder state of one IMA ADPCM channel: the last output sample and the index into the step table.
Channel :: struct {
    sample: s32;
    index: s8;
}
