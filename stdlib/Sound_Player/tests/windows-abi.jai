// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
#import "Basic";
#import "Sound_Player"; // jailint: allow(unused_import) only the Windows branch uses it

main :: () {
    #if OS == .WINDOWS {
        assert(KSAUDIO_SPEAKER_STEREO == 3 && KSAUDIO_SPEAKER_5POINT1_SURROUND == 0x60f);
        #assert size_of(WAVEFORMATEXTENSIBLE) == 40;
        #assert size_of(DSBUFFERDESC) == 40;
        #assert size_of(IDirectSound8) == size_of(*void);
        #assert size_of(IDirectSoundBuffer8Vtable) == 24 * size_of(*void);
        format: WAVEFORMATEXTENSIBLE;

        init_wave_format(*format.Format, 2);
        assert(format.Format.nChannels == 2 && format.Format.nSamplesPerSec == 44100);
        assert(format.Format.nBlockAlign == 4 && format.Format.nAvgBytesPerSec == 176400);
        init_KSDATAFORMAT_SUBTYPE_PCM(*format.SubFormat);
        assert(format.SubFormat.Data1 == 1 && format.SubFormat.Data3 == 0x10);
    }

    print("ok\n");
}

// Ours: DirectSound binding layout checked against the Windows headers
//= exit 0
