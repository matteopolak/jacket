// Run by tools/bindings/recipe_tests.py for each tested version of the `steam-audio` recipe.

#import "Basic";
#import "Extensions/Bindings/Steam_Audio";

RATE  :: 44100;
FRAME :: 1024;

main :: () {
    print("version %.%.%\n", STEAMAUDIO_VERSION_MAJOR, STEAMAUDIO_VERSION_MINOR, STEAMAUDIO_VERSION_PATCH);

    context_settings: IPLContextSettings;
    context_settings.version = cast(u32) ((STEAMAUDIO_VERSION_MAJOR << 16) | (STEAMAUDIO_VERSION_MINOR << 8) | STEAMAUDIO_VERSION_PATCH);
    ipl_context: IPLContext;
    assert(iplContextCreate(*context_settings, *ipl_context) == IPL_STATUS_SUCCESS);
    defer iplContextRelease(*ipl_context);

    audio := IPLAudioSettings.{samplingRate = RATE, frameSize = FRAME};

    // The HRTF built into the library.
    hrtf_settings: IPLHRTFSettings;
    hrtf_settings.type = IPL_HRTFTYPE_DEFAULT;
    hrtf_settings.volume = 1;
    hrtf: IPLHRTF;
    assert(iplHRTFCreate(ipl_context, *audio, *hrtf_settings, *hrtf) == IPL_STATUS_SUCCESS);
    defer iplHRTFRelease(*hrtf);

    effect_settings: IPLBinauralEffectSettings;
    effect_settings.hrtf = hrtf;
    effect: IPLBinauralEffect;
    assert(iplBinauralEffectCreate(ipl_context, *audio, *effect_settings, *effect) == IPL_STATUS_SUCCESS);
    defer iplBinauralEffectRelease(*effect);

    input, output: IPLAudioBuffer;
    assert(iplAudioBufferAllocate(ipl_context, 1, FRAME, *input) == IPL_STATUS_SUCCESS);
    defer iplAudioBufferFree(ipl_context, *input);
    assert(iplAudioBufferAllocate(ipl_context, 2, FRAME, *output) == IPL_STATUS_SUCCESS);
    defer iplAudioBufferFree(ipl_context, *output);

    params: IPLBinauralEffectParams;
    params.direction = .{x = 1, y = 0, z = 0}; // To the listener's right.
    params.interpolation = IPL_HRTFINTERPOLATION_NEAREST;
    params.spatialBlend = 1;
    params.hrtf = hrtf;

    left, right, difference: float;
    seed: u32 = 1;
    for frame: 0..7 {
        // The same noise on every system.
        for 0..FRAME - 1 {
            seed = seed * 1664525 + 1013904223;
            input.data[0][it] = cast(float) (seed >> 16) / 65536.0 - 0.5;
        }
        iplBinauralEffectApply(effect, *params, *input, *output);
        for 0..FRAME - 1 {
            l := output.data[0][it];
            r := output.data[1][it];
            left += l * l;
            right += r * r;
            difference += (l - r) * (l - r);
        }
    }

    assert(difference > 0.01, "the ears are the same: %", difference);
    assert(right > 1.5 * left, "left %, right %", left, right);

    print("ok\n");
}
