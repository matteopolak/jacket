// Audio output with a producer callback or a ring buffer, and pause and seek that take effect at
// once, a device that plays it on the system's audio, and bounded decoding of WAV and Ogg Vorbis files.
//
// Output: The controller holds no device. A [Audio_Sink] is whatever plays frames (the
// [Audio_Device] of this module is one), so the logic runs, and is tested, without hardware.
//
// - [Audio_Producer] fills interleaved `s16` frames on request; the output pulls from it in [feed].
// - Or write frames yourself with [write] when there is no producer.
// - [pause], [resume] and [seek] reach the sink before they return: [seek] drops everything buffered,
//   in the ring and in the sink, and starts the new position at once.
// - [position] counts source frames heard, not frames queued.
//
// ```jai
// Tone :: struct {
//     next: s64;
// }
// Held :: struct {
//     frames: s64;
//     paused: bool;
// }
//
// fill :: (data: *void, out: [] s16) -> s64 {
//     tone := cast(*Tone) data;
//     for out {
//         out[it_index] = cast,trunc(s16) (tone.next + it_index);
//     }
//     tone.next += out.count;
//     return out.count;
// }
//
// seek_to :: (data: *void, frame: s64) -> bool {
//     (cast(*Tone) data).next = frame;
//     return true;
// }
//
// put :: (data: *void, samples: [] s16) -> bool {
//     (cast(*Held) data).frames += samples.count;
//     return true;
// }
//
// queued :: (data: *void) -> s64 {
//     return (cast(*Held) data).frames;
// }
// clear :: (data: *void) {
//     (cast(*Held) data).frames = 0;
// }
// pause_to :: (data: *void, paused: bool) {
//     (cast(*Held) data).paused = paused;
// }
//
// tone: Tone;
// held: Held;
// output := make_output(.{ *held, put, queued, clear, pause_to, null }, .{ *tone, fill, seek_to }, 48000, 1);
// defer close_output(*output);
//
// feed(*output);
// assert(held.frames == queued_limit(*output));
// assert(seek(*output, 1000) && position(*output) == 1000);
// pause(*output);
// assert(held.paused);
// ```
//
// Everything on an [Audio_Output] belongs to one thread; call [feed] every few milliseconds from it,
// as often as the latency you want to hold. A [Audio_Ring] alone is safe between one writing and one
// reading thread.
//
// Device: `Audio_Device` plays an `Audio_Output` on the system's default audio device: the system's own audio API on macOS
// (an AudioQueue), Linux (PulseAudio, which PipeWire also serves, else ALSA) and Windows (WASAPI), and WebAudio in the
// browser. A program that already uses SDL3 can play through it instead with `#import "Extensions/Audio"(SDL3 = true);`.
// After `pause` the device stops pulling at once. `seek` clears what is queued; what the system already handed to the
// hardware (a few milliseconds) may still sound. `position` counts frames still queued as unplayed, so it can run ahead of
// what is audible by that hardware buffer.
//
// ```jai,no_run,only(linux, macos, windows)
// #import "Extensions/Audio";
//
// fill :: (data: *void, out: [] s16) -> s64 {
//     for *out it.* = 0;
//     return out.count;
// }
//
// device: Audio_Device;
// if open_device(*device, 48000, 2, .{ null, fill, null }) {
//     defer close_device(*device);
//     feed(*device.output); // call this every few milliseconds
//     pause(*device.output);
// }
// ```
//
// Stream: a `Reader` decodes WAV (PCM and IMA ADPCM) and Ogg Vorbis files without loading them whole, and seeks. It owns its
// file and a scratch block, and reads tags from Vorbis comments and from a WAV file's RIFF INFO list. Ogg Vorbis is not
// available on wasm. @experimental

// SDL3: play through SDL3's audio instead of the system's own API, for programs that already use SDL3.
#module_parameters(SDL3 := false);

#scope_file

#load "output.jai";
#load "stream.jai";

#if OS == .MACOS || OS == .WINDOWS || OS == .LINUX || OS == .WASM {
    #load "device.jai";
}
