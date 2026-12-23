// Run by tools/bindings/recipe_tests.py for each tested version of the `miniaudio` recipe. It opens
// no audio device, so it runs on a machine without one.

#import "Basic";
#import "Extensions/Bindings/Miniaudio";

main :: () {
    print("version %\n", to_string(ma_version_string()));

    // A waveform writes into the program's buffer through a record the library fills.
    config := ma_waveform_config_init(.ma_format_f32, 1, 48000, .ma_waveform_type_square, 0.5, 440);
    wave: ma_waveform;

    assert(ma_waveform_init(*config, *wave) == .MA_SUCCESS);
    defer ma_waveform_uninit(*wave);

    samples: [64] float;
    read: u64;

    assert(ma_waveform_read_pcm_frames(*wave, samples.data, samples.count, *read) == .MA_SUCCESS);
    assert(read == 64);
    assert(samples[0] == 0.5 || samples[0] == -0.5);
    assert(ma_get_bytes_per_sample(.ma_format_s16) == 2);

    // On Apple systems Core Audio itself must start, with or without a sound device: a failure there
    // leaves miniaudio on its null backend, which plays nothing and reports no error.
    audio: ma_context;

    assert(ma_context_init(null, 0, null, *audio) == .MA_SUCCESS);
    defer ma_context_uninit(*audio);

    print("backend %\n", to_string(ma_get_backend_name(audio.backend)));
    #if OS == .MACOS assert(audio.backend == .ma_backend_coreaudio);

    print("ok\n");
}
