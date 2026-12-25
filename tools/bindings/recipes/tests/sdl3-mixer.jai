// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3-mixer` recipe. It mixes into memory,
// so it opens no audio device.

#import "Basic";
#import "Extensions/Bindings/Ogg";
#import "Extensions/Bindings/Opus";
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
    for string.["WAV", "DRFLAC", "DRMP3", "VORBIS", "OPUS", "WAVPACK", "XMP"] assert(array_find(decoders, it), "no % in %", it, decoders);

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

    // A second of silence as an Ogg Opus stream, which opusfile reads back.
    ogg := opus_file();

    silence := MIX_LoadAudio_IO(mixer, SDL_IOFromConstMem(ogg.data, xx ogg.count), false, true);

    assert(silence != null, "%", to_string(SDL_GetError()));
    defer MIX_DestroyAudio(silence);
    assert(MIX_GetAudioDuration(silence) == 48000, "% frames", MIX_GetAudioDuration(silence));

    wavpack(mixer, track);
    module_file(mixer, track);
    print("ok\n");
}

// The `FRAMES` frames of 1000 of the WAV file above, packed by `wavpack` 5.9.0.
WAVPACK_FILE :: u8.[
    0x77, 0x76, 0x70, 0x6b, 0x80, 0x00, 0x00, 0x00, 0x10, 0x04, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x05, 0x19, 0x1c, 0x15, 0x7f, 0x67, 0xf2, 0x2f,
    0x68, 0x02, 0x77, 0x61, 0x76, 0x00, 0x21, 0x16, 0x52, 0x49, 0x46, 0x46, 0xa4, 0x00, 0x00, 0x00,
    0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74, 0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00,
    0x80, 0xbb, 0x00, 0x00, 0x00, 0x77, 0x01, 0x00, 0x02, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61,
    0x80, 0x00, 0x00, 0x00, 0x42, 0x03, 0x57, 0x57, 0x47, 0x56, 0x48, 0x00, 0x43, 0x01, 0x7f, 0x00,
    0x04, 0x02, 0xf7, 0x07, 0xf7, 0x07, 0x05, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x09, 0x02,
    0x00, 0x03, 0x00, 0x00, 0x65, 0x02, 0x00, 0x00, 0x00, 0x00, 0x2a, 0x00, 0x8a, 0x01, 0x00, 0x00,
    0x7f, 0xc0, 0x2f, 0x02, 0x68, 0x7a, 0xab, 0xe4,
];

wavpack :: (mixer: *MIX_Mixer, track: *MIX_Track) {
    audio := MIX_LoadAudio_IO(mixer, SDL_IOFromConstMem(WAVPACK_FILE.data, WAVPACK_FILE.count), false, true);

    assert(audio != null, "%", to_string(SDL_GetError()));
    defer MIX_DestroyAudio(audio);
    assert(MIX_GetAudioDuration(audio) == FRAMES);
    assert(MIX_SetTrackAudio(track, audio));
    assert(MIX_PlayTrack(track, 0));

    mixed: [FRAMES] s16;

    assert(MIX_Generate(mixer, mixed.data, size_of(type_of(mixed))) == size_of(type_of(mixed)));
    for mixed assert(it == 1000, "sample % is %", it_index, it);
}

// A four-channel MOD module that holds one note of a square wave.
module_file :: (mixer: *MIX_Mixer, track: *MIX_Track) {
    mod: [..] u8;

    for 1..20 + 31 * 30 array_add(*mod, 0);

    // The first sample: 32 words long, at full volume, repeated whole.
    mod[43] = 32;
    mod[45] = 64;
    mod[49] = 32;

    array_add(*mod, 1); // one pattern in the song
    array_add(*mod, 127);
    for 1..128 array_add(*mod, 0);

    text(*mod, "M.K.");

    first := mod.count;

    for 1..64 * 4 * 4 array_add(*mod, 0);

    // Sample 1 at period 428, on the first row of the first channel.
    mod[first + 0] = 0x01;
    mod[first + 1] = 0xac;
    mod[first + 2] = 0x10;

    for 0..63 array_add(*mod, ifx it < 32 then 100 else 156);

    audio := MIX_LoadAudio_IO(mixer, SDL_IOFromConstMem(mod.data, xx mod.count), false, true);

    assert(audio != null, "%", to_string(SDL_GetError()));
    defer MIX_DestroyAudio(audio);
    assert(MIX_SetTrackAudio(track, audio));
    assert(MIX_PlayTrack(track, 0));

    mixed: [4800] s16;
    loudest: s16;

    assert(MIX_Generate(mixer, mixed.data, size_of(type_of(mixed))) == size_of(type_of(mixed)));
    for mixed loudest = max(loudest, it);

    assert(loudest > 1000, "loudest sample %", loudest);
}

// 50 packets of 20 ms after the two headers of RFC 7845, without pre-skip.
opus_file :: () -> [] u8 {
    bytes: [..] u8;
    error: s32;
    encoder := opus_encoder_create(48000, 1, OPUS_APPLICATION_AUDIO, *error);

    assert(encoder != null);
    defer opus_encoder_destroy(encoder);

    stream: ogg_stream_state;

    assert(ogg_stream_init(*stream, 1) == 0);
    defer ogg_stream_clear(*stream);

    head: [..] u8;

    text(*head, "OpusHead");
    little(*head, 1, 1); // Version.
    little(*head, 1, 1); // Channels.
    little(*head, 0, 2); // Pre-skip.
    little(*head, 48000, 4);
    little(*head, 0, 3); // Gain and channel mapping.
    add_packet(*bytes, *stream, head, 0, 0, last = false);

    tags: [..] u8;

    text(*tags, "OpusTags");
    little(*tags, 0, 4); // Vendor.
    little(*tags, 0, 4); // Comments.
    add_packet(*bytes, *stream, tags, 1, 0, last = false);

    pcm: [960] s16;
    packet: [4000] u8;

    for 1..50 {
        size := opus_encode(encoder, pcm.data, pcm.count, packet.data, packet.count);
        assert(size > 0);
        data := array_view(packet, 0, size);
        add_packet(*bytes, *stream, data, it + 1, it * pcm.count, last = it == 50);
    }

    return bytes;
}

// Each packet has a page of its own.
add_packet :: (bytes: *[..] u8, stream: *ogg_stream_state, data: [] u8, number: s64, granule: s64, last: bool) {
    packet: ogg_packet;
    packet.packet = data.data;
    packet.bytes = xx data.count;
    packet.b_o_s = xx ifx number == 0 then 1 else 0;
    packet.e_o_s = xx ifx last then 1 else 0;
    packet.granulepos = granule;
    packet.packetno = number;
    assert(ogg_stream_packetin(stream, *packet) == 0);

    page: ogg_page;

    while ogg_stream_flush(stream, *page) {
        for 0..page.header_len - 1 array_add(bytes, page.header[it]);
        for 0..page.body_len - 1 array_add(bytes, page.body[it]);
    }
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
