// Plays an [Audio_Output] on the system's default audio device: the system's own audio API on macOS,
// Linux and Windows (native.jai), and WebAudio on a page (`OS == .WASM`, through the host calls of
// crates/jai-wasm/js/audio_host.mjs). The public procedures are the same everywhere.
//
// A program that already uses SDL3 can play through SDL3's audio instead, with
// `#import "Extensions/Audio"(SDL3 = true);`, with SDL3 built by `jacket dep sync`. SDL3 is never
// needed otherwise.
//
// Pause and seek reach the device before they return. After [pause] the device stops pulling at
// once. [seek] clears what is queued; what the system already handed to the hardware (a few
// milliseconds, set by the driver) may still sound. [position] counts frames still queued as
// unplayed, so it can run ahead of what is audible by that hardware buffer.
//
// In the browser the page must provide the audio host (`createAudioHost`); without it [open_device]
// fails with `error` set. Browsers keep audio suspended until the user touches the page, so sound
// starts at the first key press or click after the device opens; frames queue until then.

#scope_export

#if OS == .WASM {
    #load "wasm.jai";
} else #if SDL3 {
    #load "sdl.jai";
} else {
    #load "native.jai";
}
