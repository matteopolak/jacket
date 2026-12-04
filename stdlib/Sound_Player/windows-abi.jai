// The parts of DirectSound and the Windows speaker-mask definitions the Windows backend needs. Values and
// layouts follow dsound.h, mmreg.h and ksmedia.h; only the interface methods in use are typed, the rest
// of the vtable slots are pointers kept for their offsets.

#scope_file
W :: #import "Windows";
#scope_export

// The result DirectSound returns on success.
DS_OK :: 0;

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

// IDirectSoundBuffer8.GetStatus bits
DSBSTATUS_PLAYING :: 0x001;
// The buffer's memory was lost and must be restored.
DSBSTATUS_BUFFERLOST :: 0x002;
// The buffer is playing in a loop.
DSBSTATUS_LOOPING :: 0x004;
// The buffer is in hardware memory.
DSBSTATUS_LOCHARDWARE :: 0x008;
// The buffer is in software memory.
DSBSTATUS_LOCSOFTWARE :: 0x010;
// The system ended the buffer.
DSBSTATUS_TERMINATED :: 0x020;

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

// The speaker configuration in the low byte of a `GetSpeakerConfig` result.
CONFIG :: (speaker_config: s32) -> DSSPEAKER {
    return cast(DSSPEAKER) (speaker_config & 0xff);
}

// The speaker geometry in bits 16 to 23 of a `GetSpeakerConfig` result.
GEOMETRY :: (speaker_config: s32) -> u8 {
    return cast(u8) ((speaker_config >> 16) & 0xff);
}

// Speaker position bits of a channel mask.
SPEAKER_FRONT_LEFT :: 0x1;
// The front right speaker position.
SPEAKER_FRONT_RIGHT :: 0x2;
// The front center speaker position.
SPEAKER_FRONT_CENTER :: 0x4;
// The low-frequency (subwoofer) position.
SPEAKER_LOW_FREQUENCY :: 0x8;
// The back left speaker position.
SPEAKER_BACK_LEFT :: 0x10;
// The back right speaker position.
SPEAKER_BACK_RIGHT :: 0x20;
// The position between the front left and front center speakers.
SPEAKER_FRONT_LEFT_OF_CENTER :: 0x40;
// The position between the front right and front center speakers.
SPEAKER_FRONT_RIGHT_OF_CENTER :: 0x80;
// The back center speaker position.
SPEAKER_BACK_CENTER :: 0x100;
// The side left speaker position.
SPEAKER_SIDE_LEFT :: 0x200;
// The side right speaker position.
SPEAKER_SIDE_RIGHT :: 0x400;
// The top center speaker position.
SPEAKER_TOP_CENTER :: 0x800;
// The top front left speaker position.
SPEAKER_TOP_FRONT_LEFT :: 0x1000;
// The top front center speaker position.
SPEAKER_TOP_FRONT_CENTER :: 0x2000;
// The top front right speaker position.
SPEAKER_TOP_FRONT_RIGHT :: 0x4000;
// The top back left speaker position.
SPEAKER_TOP_BACK_LEFT :: 0x8000;
// The top back center speaker position.
SPEAKER_TOP_BACK_CENTER :: 0x10000;
// The top back right speaker position.
SPEAKER_TOP_BACK_RIGHT :: 0x20000;

// Channel masks for the standard layouts.
KSAUDIO_SPEAKER_MONO :: SPEAKER_FRONT_CENTER;
// Stereo: front left and front right.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:438]
KSAUDIO_SPEAKER_STEREO :: SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT;
// Four speakers: front and back, left and right.
KSAUDIO_SPEAKER_QUAD :: SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_BACK_LEFT | SPEAKER_BACK_RIGHT;
// Front left, front right, front center and back center.
KSAUDIO_SPEAKER_SURROUND :: SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_FRONT_CENTER | SPEAKER_BACK_CENTER;

// 5.1 with back speakers: front left, right and center, low frequency, back left and right.
KSAUDIO_SPEAKER_5POINT1 ::
    SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_FRONT_CENTER | SPEAKER_LOW_FREQUENCY
    | SPEAKER_BACK_LEFT | SPEAKER_BACK_RIGHT;

// 5.1 with side speakers: front left, right and center, low frequency, side left and right.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:440]
KSAUDIO_SPEAKER_5POINT1_SURROUND ::
    SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_FRONT_CENTER | SPEAKER_LOW_FREQUENCY
    | SPEAKER_SIDE_LEFT | SPEAKER_SIDE_RIGHT;

// 7.1: 5.1 with back speakers, plus the positions between front left, front right and center.
KSAUDIO_SPEAKER_7POINT1 ::
    SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_FRONT_CENTER | SPEAKER_LOW_FREQUENCY
    | SPEAKER_BACK_LEFT | SPEAKER_BACK_RIGHT | SPEAKER_FRONT_LEFT_OF_CENTER | SPEAKER_FRONT_RIGHT_OF_CENTER;

// 7.1 with side speakers: 5.1 with back speakers, plus side left and right.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 0:34:51], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:25:45]
KSAUDIO_SPEAKER_7POINT1_SURROUND ::
    SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT | SPEAKER_FRONT_CENTER | SPEAKER_LOW_FREQUENCY
    | SPEAKER_BACK_LEFT | SPEAKER_BACK_RIGHT | SPEAKER_SIDE_LEFT | SPEAKER_SIDE_RIGHT;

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
init_wave_format :: (using w: *Wav.Waveformatex, nchannels: s16) {
    wFormatTag = WAVE_FORMAT_EXTENSIBLE;
    nChannels = nchannels;
    nSamplesPerSec = OUTPUT_SAMPLING_RATE;
    wBitsPerSample = 16;
    nBlockAlign = nchannels * wBitsPerSample / 8;
    nAvgBytesPerSec = nSamplesPerSec * nBlockAlign;
    cbSize = 22;
}

// Sets `dest` to KSDATAFORMAT_SUBTYPE_PCM, {00000001-0000-0010-8000-00AA00389B71}.
// Sources: [@nahuakang/handmade, src/win32_handmade.jai:444]
init_KSDATAFORMAT_SUBTYPE_PCM :: (dest: *W.GUID) {
    dest.* = .{ 0x00000001, 0x0000, 0x0010, .[0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71] };
}

// State passed through the device enumeration callback.
Enumeration_Callback_Data :: struct {
    outer_context: #Context;
    devices: [..] Output_Device;
}

// A DirectSound 8 device. Its methods are in `vtable`.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:938], [@nahuakang/handmade, src/dsound.jai:7]
IDirectSound8 :: struct {
    #as unknown: W.IUnknown;
    #overlay (unknown.vtable) using vtable: *IDirectSound8Vtable;
}

// A DirectSound 8 buffer. Its methods are in `vtable`.
// Sources: [@awayofmusic/awayofmusic, platform_thegame.jai:939], [@nahuakang/handmade, src/win32_handmade.jai:144]
IDirectSoundBuffer8 :: struct {
    #as unknown: W.IUnknown;
    #overlay (unknown.vtable) using vtable: *IDirectSoundBuffer8Vtable;
}

// Slots typed *void are not called.
IDirectSound8Vtable :: struct {
    #as using base: W.IUnknown_VTable;
    CreateSoundBuffer: (dsound: *IDirectSound8, desc: *DSBUFFERDESC, buffer: **IDirectSoundBuffer8, outer: **void = null) -> s32 #c_call;
    GetCaps: *void;
    DuplicateSoundBuffer: *void;
    SetCooperativeLevel: (dsound: *IDirectSound8, hwnd: W.HWND, level: s32) -> s32 #c_call;
    Compact: *void;
    GetSpeakerConfig: (dsound: *IDirectSound8, config: *s32) -> s32 #c_call;
    SetSpeakerConfig: *void;
    Initialize: *void;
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
