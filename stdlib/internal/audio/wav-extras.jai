// What a WAV file adds for ADPCM data: how many samples one block holds, and the sample count its `fact` chunk claims (0 when
// it has none).
Wav_Extras :: struct {
    wSamplesPerBlock: s32;
    wSamplesAccordingToFactChunk: s32;
}
