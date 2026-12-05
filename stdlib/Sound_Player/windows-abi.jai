// The parts of DirectSound and the Windows speaker-mask definitions the Windows backend needs. Values and
// layouts follow dsound.h, mmreg.h and ksmedia.h; only the interface methods in use are typed, the rest
// of the vtable slots are pointers kept for their offsets.

#scope_file
W :: #import "Windows";
#scope_export

// DSBUFFERDESC.dwFlags
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1045], [@nahuakang/handmade, src/win32_handmade.jai:426]
DSBCAPS_PRIMARYBUFFER :: 0x1;
// The buffer's volume can be changed.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1063]
DSBCAPS_CTRLVOLUME :: 0x80;
// The buffer keeps playing when the window is not in focus.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1063]
DSBCAPS_GLOBALFOCUS :: 0x08000;
// The play cursor position is accurate.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1063], [@nahuakang/handmade, src/win32_handmade.jai:464]
DSBCAPS_GETCURRENTPOSITION2 :: 0x10000;

// IDirectSoundBuffer8.Play flags
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:546], [@nahuakang/handmade, src/win32_handmade.jai:871]
DSBPLAY_LOOPING :: 0x01;

// A primary buffer is sized by the driver.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:427]
PRIMARY_BUFFER_SIZE_IN_BYTES :: 0;

// Speaker configurations reported by IDirectSound8.GetSpeakerConfig. The low byte is the configuration
// and bits 16 to 23 the speaker geometry; use `CONFIG` and `GEOMETRY` to split them.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:55]
DSSPEAKER :: enum {
    HEADPHONE :: 1;
    MONO :: 2;
    QUAD :: 3;
    STEREO :: 4;
    SURROUND :: 5;
    _5POINT1 :: 6;
    _5POINT1_BACK :: _5POINT1;
    _5POINT1_SURROUND :: 9;
    _7POINT1 :: 7;
    _7POINT1_SURROUND :: 8;
    _7POINT1_WIDE :: _7POINT1;
}

// Stereo: front left and front right.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:438]
KSAUDIO_SPEAKER_STEREO :: SPKR_FRONT_LEFT | SPKR_FRONT_RIGHT;

// 5.1 with side speakers: front left, right and center, low frequency, side left and right.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:440]
KSAUDIO_SPEAKER_5POINT1_SURROUND ::
    SPKR_FRONT_LEFT | SPKR_FRONT_RIGHT | SPKR_FRONT_CENTER | SPKR_LOW_FREQUENCY
    | SPKR_SIDE_LEFT | SPKR_SIDE_RIGHT;

// 7.1 with side speakers: 5.1 with back speakers, plus side left and right.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:51], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:25:45]
KSAUDIO_SPEAKER_7POINT1_SURROUND ::
    SPKR_FRONT_LEFT | SPKR_FRONT_RIGHT | SPKR_FRONT_CENTER | SPKR_LOW_FREQUENCY
    | SPKR_BACK_LEFT | SPKR_BACK_RIGHT | SPKR_SIDE_LEFT | SPKR_SIDE_RIGHT;

// `WAVEFORMATEX.wFormatTag` for a format described by a WAVEFORMATEXTENSIBLE.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:447]
WAVE_FORMAT_EXTENSIBLE :: 0xFFFE;

// WAVEFORMATEX followed by the extension of mmreg.h: 40 bytes.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:445]
WAVEFORMATEXTENSIBLE :: struct {
    Format: Wav.Waveformatex;
    wValidBitsPerSample: s16;
    dwChannelMask: s32;
    SubFormat: W.GUID;
}

// DSBUFFERDESC: 40 bytes on 64-bit targets.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:1043], [@nahuakang/handmade, src/win32_handmade.jai:424]
DSBUFFERDESC :: struct {
    dwSize: s32;
    dwFlags: s32;
    dwBufferBytes: s32;
    dwReserved: s32;
    lpwfxFormat: *Wav.Waveformatex;
    guid3DAlgorithm: W.GUID;
}

// DSBCAPS, filled in by IDirectSoundBuffer8.GetCaps.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:55]
DSBUFFERCAPS :: struct {
    dwSize: s32;
    dwFlags: s32;
    dwBufferBytes: s32;
    dwUnlockTransferRate: s32;
    dwPlayCpuOverhead: s32;
}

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
IDirectSound8 :: struct {
    #as unknown: W.IUnknown;
    #overlay (unknown.vtable) using vtable: *DirectSound8_Methods;
}

// A DirectSound 8 buffer. Its methods are in `vtable`.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:939], [@nahuakang/handmade, src/win32_handmade.jai:144]
IDirectSoundBuffer8 :: struct {
    #as unknown: W.IUnknown;
    #overlay (unknown.vtable) using vtable: *IDirectSoundBuffer8Vtable;
}

// The methods of an `IDirectSoundBuffer8`. Slots typed `*void` are not called.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:55]
IDirectSoundBuffer8Vtable :: struct {
    #as using base: W.IUnknown_VTable;
    GetCaps: (buffer: *IDirectSoundBuffer8, caps: *DSBUFFERCAPS) -> s32 #c_call;
    GetCurrentPosition: (buffer: *IDirectSoundBuffer8, pdwCurrentPlayCursor: *s32, pdwCurrentWriteCursor: *s32) -> s32 #c_call;
    GetFormat: *void;
    GetVolume: *void;
    GetPan: *void;
    GetFrequency: *void;
    GetStatus: (buffer: *IDirectSoundBuffer8, pdwStatus: *s32) -> s32 #c_call;
    Initialize: *void;
    Lock: (buffer: *IDirectSoundBuffer8, dwOffset: s32, dwBytes: s32, pvAudioPtr1: **void, dwAudioBytes1: *s32, pvAudioPtr2: **void, dwAudioBytes2: *s32, dwFlags: s32) -> s32 #c_call;
    Play: (buffer: *IDirectSoundBuffer8, dwReserved1: s32, dwPriority: s32, dwFlags: s32) -> s32 #c_call;
    SetCurrentPosition: *void;
    SetFormat: (buffer: *IDirectSoundBuffer8, format: *Wav.Waveformatex) -> s32 #c_call;
    SetVolume: *void;
    SetPan: *void;
    SetFrequency: *void;
    Stop: (buffer: *IDirectSoundBuffer8) -> s32 #c_call;
    Unlock: (buffer: *IDirectSoundBuffer8, pvAudioPtr1: *void, dwAudioBytes1: s32, pvAudioPtr2: *void, dwAudioBytes2: s32) -> s32 #c_call;
    Restore: (buffer: *IDirectSoundBuffer8) -> s32 #c_call;
    SetFX: *void;
    AcquireResources: *void;
    GetObjectInPath: *void;
}
