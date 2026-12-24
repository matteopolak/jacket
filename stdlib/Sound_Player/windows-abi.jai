// The parts of DirectSound and the Windows speaker-mask definitions the Windows backend needs: names for the
// declarations `internal/bindings/directsound` generates from the Windows headers.

#scope_file
Ds :: #import "internal/bindings/directsound";
W :: #import "internal/bindings/windows-api/com";
#scope_export

// DSBUFFERDESC.dwFlags
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1045], [@nahuakang/handmade, src/win32_handmade.jai:426]
DSBCAPS_PRIMARYBUFFER :: Ds.DSBCAPS_PRIMARYBUFFER;
// The buffer's volume can be changed.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1063]
DSBCAPS_CTRLVOLUME :: Ds.DSBCAPS_CTRLVOLUME;
// The buffer keeps playing when the window is not in focus.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1063]
DSBCAPS_GLOBALFOCUS :: Ds.DSBCAPS_GLOBALFOCUS;
// The play cursor position is accurate.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1063], [@nahuakang/handmade, src/win32_handmade.jai:464]
DSBCAPS_GETCURRENTPOSITION2 :: Ds.DSBCAPS_GETCURRENTPOSITION2;

// IDirectSoundBuffer8.Play flags
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:546], [@nahuakang/handmade, src/win32_handmade.jai:871]
DSBPLAY_LOOPING :: Ds.DSBPLAY_LOOPING;

// A primary buffer is sized by the driver.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:427]
PRIMARY_BUFFER_SIZE_IN_BYTES :: 0;

// Speaker configurations reported by IDirectSound8.GetSpeakerConfig. The low byte is the configuration
// and bits 16 to 23 the speaker geometry.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:55]
DSSPEAKER :: enum {
    HEADPHONE :: Ds.DSSPEAKER_HEADPHONE;
    MONO :: Ds.DSSPEAKER_MONO;
    QUAD :: Ds.DSSPEAKER_QUAD;
    STEREO :: Ds.DSSPEAKER_STEREO;
    SURROUND :: Ds.DSSPEAKER_SURROUND;
    _5POINT1 :: Ds.DSSPEAKER_5POINT1;
    _5POINT1_BACK :: Ds.DSSPEAKER_5POINT1_BACK;
    _5POINT1_SURROUND :: Ds.DSSPEAKER_5POINT1_SURROUND;
    _7POINT1 :: Ds.DSSPEAKER_7POINT1;
    _7POINT1_SURROUND :: Ds.DSSPEAKER_7POINT1_SURROUND;
    _7POINT1_WIDE :: Ds.DSSPEAKER_7POINT1_WIDE;
}

// Stereo: front left and front right.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:438]
KSAUDIO_SPEAKER_STEREO :: Ds.KSAUDIO_SPEAKER_STEREO;

// 5.1 with side speakers: front left, right and center, low frequency, side left and right.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:440]
KSAUDIO_SPEAKER_5POINT1_SURROUND :: Ds.KSAUDIO_SPEAKER_5POINT1_SURROUND;

// 7.1 with side speakers: 5.1 with back speakers, plus side left and right.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:51], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:25:45]
KSAUDIO_SPEAKER_7POINT1_SURROUND :: Ds.KSAUDIO_SPEAKER_7POINT1_SURROUND;

// `WAVEFORMATEX.wFormatTag` for a format described by a WAVEFORMATEXTENSIBLE.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:447]
WAVE_FORMAT_EXTENSIBLE :: Ds.WAVE_FORMAT_EXTENSIBLE;

// WAVEFORMATEX followed by the extension of mmreg.h: 40 bytes.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:445]
WAVEFORMATEXTENSIBLE :: Ds.WAVEFORMATEXTENSIBLE;

// DSBUFFERDESC: 40 bytes on 64-bit targets.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1043], [@nahuakang/handmade, src/win32_handmade.jai:424]
DSBUFFERDESC :: Ds.DSBUFFERDESC;

// DSBCAPS, filled in by IDirectSoundBuffer8.GetCaps.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:55]
DSBUFFERCAPS :: Ds.DSBCAPS;

// Fills `format` for 16-bit PCM at the output rate with `nchannels` channels as an extensible format.
// Set `dwChannelMask` and the sub-format separately.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:446]
init_wave_format :: (w: *Wav.Waveformatex, nchannels: s16) {
    w.wFormatTag = WAVE_FORMAT_EXTENSIBLE;
    w.nChannels = nchannels;
    w.nSamplesPerSec = OUTPUT_SAMPLING_RATE;
    w.wBitsPerSample = 16;
    w.nBlockAlign = nchannels * w.wBitsPerSample / 8;
    w.nAvgBytesPerSec = w.nSamplesPerSec * w.nBlockAlign;
    w.cbSize = 22;
}

// Sets `dest` to KSDATAFORMAT_SUBTYPE_PCM, {00000001-0000-0010-8000-00AA00389B71}.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:444]
init_KSDATAFORMAT_SUBTYPE_PCM :: (dest: *W.GUID) {
    dest.* = .{ 0x00000001, 0x0000, 0x0010, .[0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71] };
}

// A DirectSound 8 device. Its methods are in `vtable`.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:938], [@nahuakang/handmade, src/dsound.jai:7]
IDirectSound8 :: Ds.IDirectSound8;

// A DirectSound 8 buffer. Its methods are in `vtable`.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:939], [@nahuakang/handmade, src/win32_handmade.jai:144]
IDirectSoundBuffer8 :: Ds.IDirectSoundBuffer8;

// The methods of an `IDirectSoundBuffer8`.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:55]
IDirectSoundBuffer8Vtable :: Ds.IDirectSoundBuffer8_VTable;
