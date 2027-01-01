// Run by tools/bindings/recipe_tests.py for each tested version of the `steam-audio` recipe.

#import "Basic";
#import "Extensions/Bindings/SteamAudio";
#import "Math";

FRAME :: 1024;

main :: () {
    context_settings: IPLContextSettings;

    context_settings.version = STEAMAUDIO_VERSION;

    audio: IPLContext;

    assert(iplContextCreate(*context_settings, *audio) == .SUCCESS);
    defer iplContextRelease(*audio);

    format: IPLAudioSettings;

    format.samplingRate = 48000;
    format.frameSize = FRAME;

    hrtf_settings: IPLHRTFSettings;

    hrtf_settings.type = .DEFAULT;
    hrtf_settings.volume = 1;

    hrtf: IPLHRTF;

    assert(iplHRTFCreate(audio, *format, *hrtf_settings, *hrtf) == .SUCCESS);
    defer iplHRTFRelease(*hrtf);

    effect_settings: IPLBinauralEffectSettings;

    effect_settings.hrtf = hrtf;

    effect: IPLBinauralEffect;

    assert(iplBinauralEffectCreate(audio, *format, *effect_settings, *effect) == .SUCCESS);
    defer iplBinauralEffectRelease(*effect);

    mono, ears: IPLAudioBuffer;

    assert(iplAudioBufferAllocate(audio, 1, FRAME, *mono) == .SUCCESS);
    assert(iplAudioBufferAllocate(audio, 2, FRAME, *ears) == .SUCCESS);

    defer {
        iplAudioBufferFree(audio, *mono);
        iplAudioBufferFree(audio, *ears);
    }

    for 0..FRAME - 1 {
        mono.data[0][it] = sin(cast(float) it * 0.13);
    }

    // A source to the listener's right is louder in the right ear.
    params: IPLBinauralEffectParams;

    params.direction.x = 1;
    params.interpolation = .NEAREST;
    params.spatialBlend = 1;
    params.hrtf = hrtf;
    iplBinauralEffectApply(effect, *params, *mono, *ears);

    left, right: float;

    for 0..FRAME - 1 {
        left += ears.data[0][it] * ears.data[0][it];
        right += ears.data[1][it] * ears.data[1][it];
    }

    assert(right > 2 * left && left > 0, "left %, right %", left, right);
    print("version %.%.%\n", STEAMAUDIO_VERSION_MAJOR, STEAMAUDIO_VERSION_MINOR, STEAMAUDIO_VERSION_PATCH);
    print("ok\n");
}
