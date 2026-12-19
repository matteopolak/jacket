#scope_module

// DirectSound declarations the Windows output needs and that are not part of Sound_Player's public surface.

// Slots typed *void are not called.
DirectSound8_Methods :: struct {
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

// The back center speaker position.
SPKR_BACK_CENTER :: 0x100;

// The back left speaker position.
SPKR_BACK_LEFT :: 0x10;

// The back right speaker position.
SPKR_BACK_RIGHT :: 0x20;

// The front center speaker position.
SPKR_FRONT_CENTER :: 0x4;

// Speaker position bits of a channel mask.
SPKR_FRONT_LEFT :: 0x1;

// The position between the front left and front center speakers.
SPKR_FRONT_LEFT_OF_CENTER :: 0x40;

// The front right speaker position.
SPKR_FRONT_RIGHT :: 0x2;

// The position between the front right and front center speakers.
SPKR_FRONT_RIGHT_OF_CENTER :: 0x80;

// The low-frequency (subwoofer) position.
SPKR_LOW_FREQUENCY :: 0x8;

// The side left speaker position.
SPKR_SIDE_LEFT :: 0x200;

// The side right speaker position.
SPKR_SIDE_RIGHT :: 0x400;

#scope_file
W :: #import "internal/bindings/windows-api/com";
