// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3-mixer` recipe. It mixes into memory,
// so it opens no audio device.

#import "Basic";
#import "Extensions/Bindings/SDL3";
#import "Extensions/Bindings/SDL3_mixer";

FRAMES :: 64;

main :: () {
    version := MIX_Version();

    print("version %.%.%\n", version / 1_000_000, version / 1000 % 1000, version % 1000);
    assert(MIX_Init(), "%", to_string(SDL_GetError()));
    defer MIX_Quit();

    decoders: [..] string;

    for 0..MIX_GetNumAudioDecoders() - 1 array_add(*decoders, to_string(MIX_GetAudioDecoder(xx it)));
    for string.["WAV", "DRFLAC", "DRMP3", "VORBIS"] assert(array_find(decoders, it), "no % in %", it, decoders);

    spec := SDL_AudioSpec.{ format = .S16, channels = 1, freq = 48000 };
    mixer := MIX_CreateMixer(*spec);

    assert(mixer != null, "%", to_string(SDL_GetError()));
    defer MIX_DestroyMixer(mixer);

    // A WAV file of a constant sample, which the mixer decodes and plays unchanged.
    wav := wav_file(spec, 1000);

    audio := MIX_LoadAudio_IO(mixer, SDL_IOFromConstMem(wav.data, xx wav.count), false, true);

    assert(audio != null, "%", to_string(SDL_GetError()));
    defer MIX_DestroyAudio(audio);
    assert(MIX_GetAudioDuration(audio) == FRAMES);

    track := MIX_CreateTrack(mixer);

    assert(track != null);
    defer MIX_DestroyTrack(track);
    assert(MIX_SetTrackAudio(track, audio));
    assert(MIX_PlayTrack(track, 0));

    mixed: [FRAMES] s16;

    assert(MIX_Generate(mixer, mixed.data, size_of(type_of(mixed))) == size_of(type_of(mixed)));
    for mixed assert(it == 1000, "sample % is %", it_index, it);

    print("ok\n");
}

// `FRAMES` frames of `value`, as a WAV file.
wav_file :: (spec: SDL_AudioSpec, value: s16) -> [] u8 {
    bytes: [..] u8;
    data_size := FRAMES * size_of(s16);

    text(*bytes, "RIFF");
    little(*bytes, 36 + data_size, 4);
    text(*bytes, "WAVEfmt ");
    little(*bytes, 16, 4);
    little(*bytes, 1, 2); // PCM.
    little(*bytes, spec.channels, 2);
    little(*bytes, spec.freq, 4);
    little(*bytes, spec.freq * size_of(s16), 4);
    little(*bytes, size_of(s16), 2);
    little(*bytes, 16, 2);
    text(*bytes, "data");
    little(*bytes, data_size, 4);
    for 1..FRAMES little(*bytes, value, size_of(s16));

    return bytes;
}

text :: (bytes: *[..] u8, s: string) {
    for s array_add(bytes, it);
}

little :: (bytes: *[..] u8, value: s64, count: int) {
    for 0..count - 1 array_add(bytes, cast(u8, (value >> (8 * it)) & 0xff));
}
