// Audio output with a producer callback or a ring buffer, and pause and seek that take effect at
// once. This module is the controller: it holds no device. A [Audio_Sink] is whatever plays frames
// (`Extensions/Audio_Device` is one, on SDL3), so the logic runs, and is tested, without hardware.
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

// What plays the audio. Every procedure receives `data`.
//
// - `put` queues whole interleaved frames and returns false on failure.
// - `queued` is how many frames were put and are not played yet.
// - `clear` drops every queued frame at once.
// - `pause` stops or restarts playing at once; queued frames stay.
// - `close` (optional) releases the device.
Audio_Sink :: struct {
    data: *void;
    put: (data: *void, samples: [] s16) -> bool;
    queued: (data: *void) -> s64;
    clear: (data: *void);
    pause: (data: *void, paused: bool);
    close: (data: *void);
}

// Where audio comes from.
//
// - `fill` writes whole interleaved frames into `output` and returns how many frames it wrote: 0 at
//   the end of the stream, a negative number on failure. It may write fewer frames than fit.
// - `seek` repositions to a source frame and returns false if it cannot, leaving the position as it was.
//   It may be null when the source cannot seek.
Audio_Producer :: struct {
    data: *void;
    fill: (data: *void, output: [] s16) -> s64;
    seek: (data: *void, frame: s64) -> bool;
}

// Sizes in frames; 0 picks a default for the sample rate.
Audio_Output_Options :: struct {
    ring_frames: s64; // audio read ahead of the sink: a fifth of a second
    queue_frames: s64; // most the sink holds unplayed, and so most a pause or seek must discard: 50 ms
    chunk_frames: s64; // frames moved at a time: 10 ms
}

Audio_Output :: struct {
    rate: s32;
    channels: s32;
    sink: Audio_Sink;
    producer: Audio_Producer;
    ring: Audio_Ring;
    scratch: [] s16;
    queue_frames: s64;
    chunk_frames: s64;
    base: s64; // source frame of the first frame put since the last seek
    sent: s64; // frames put to the sink since the last seek
    paused: bool;
    ended: bool;
    failed: bool;
}

// A queue of whole frames. One thread may write and one may read at the same time.
Audio_Ring :: struct {
    samples: [] s16;
    channels: s64;
    frames: s64;
    read_total: s64;
    write_total: s64;
}

// A ring that holds `frames` frames of `channels` samples. Free it with [free_ring].
//
// ```jai
// ring := make_ring(4, 2);
// defer free_ring(*ring);
// assert(ring_readable(*ring) == 0 && ring_writable(*ring) == 4);
// ```
make_ring :: (frames: s64, channels: s64) -> Audio_Ring {
    ring: Audio_Ring;

    if frames <= 0 || channels <= 0 return ring;

    ring.samples = NewArray(frames * channels, s16);
    ring.channels = channels;
    ring.frames = frames;

    return ring;
}

free_ring :: (ring: *Audio_Ring) {
    array_free(ring.samples);
    ring.* = .{};
}

// Frames that can be read.
ring_readable :: (ring: *Audio_Ring) -> s64 {
    return atomic_read(*ring.write_total) - atomic_read(*ring.read_total);
}

// Frames that can be written.
ring_writable :: (ring: *Audio_Ring) -> s64 {
    return ring.frames - ring_readable(ring);
}

// Appends the whole frames of `samples` that fit and returns how many frames it took; a trailing
// partial frame is ignored.
//
// ```jai
// ring := make_ring(2, 1);
// defer free_ring(*ring);
// assert(ring_write(*ring, s16.[1, 2, 3]) == 2);
// ```
ring_write :: (ring: *Audio_Ring, samples: [] s16) -> s64 {
    if ring.channels == 0 return 0;

    count := min(samples.count / ring.channels, ring_writable(ring));
    start := atomic_read(*ring.write_total);

    for f: 0..count - 1 {
        at := ((start + f) % ring.frames) * ring.channels;

        for c: 0..ring.channels - 1 ring.samples[at + c] = samples[f * ring.channels + c];
    }

    atomic_write(*ring.write_total, start + count);

    return count;
}

// Moves up to `output.count / channels` frames out of the ring and returns how many.
//
// ```jai
// ring := make_ring(2, 1);
// defer free_ring(*ring);
// ring_write(*ring, s16.[5, 6]);
// out: [2] s16;
// assert(ring_read(*ring, out) == 2 && out[1] == 6);
// ```
ring_read :: (ring: *Audio_Ring, output: [] s16) -> s64 {
    if ring.channels == 0 return 0;

    count := min(output.count / ring.channels, ring_readable(ring));
    start := atomic_read(*ring.read_total);

    for f: 0..count - 1 {
        at := ((start + f) % ring.frames) * ring.channels;

        for c: 0..ring.channels - 1 output[f * ring.channels + c] = ring.samples[at + c];
    }

    atomic_write(*ring.read_total, start + count);

    return count;
}

// Drops everything in the ring. Call it from the reading side while the writer is idle.
ring_clear :: (ring: *Audio_Ring) {
    atomic_write(*ring.read_total, atomic_read(*ring.write_total));
}

// An output for `rate` frames a second of `channels` interleaved channels. `producer.fill` may be null
// when the caller uses [write] instead. The sink and producer data must outlive the output. Free it with
// [close_output]; it needs a stable address while in use.
//
// ```jai
// put :: (data: *void, samples: [] s16) -> bool {
//     return true;
// }
// queued :: (data: *void) -> s64 {
//     return 0;
// }
// nothing :: (data: *void) {}
// pause_to :: (data: *void, paused: bool) {}
//
// output := make_output(.{ null, put, queued, nothing, pause_to, null }, .{}, 48000, 2);
// defer close_output(*output);
// assert(position(*output) == 0 && !is_paused(*output));
// ```
make_output :: (sink: Audio_Sink, producer: Audio_Producer, rate: s32, channels: s32, options := Audio_Output_Options.{}) -> Audio_Output {
    output: Audio_Output;

    output.rate = rate;
    output.channels = channels;
    output.sink = sink;
    output.producer = producer;

    if rate <= 0 || channels <= 0 {
        output.failed = true;
        return output;
    }

    ring_frames := ifx options.ring_frames > 0 then options.ring_frames else max(cast(s64) 1, cast(s64) rate / 5);

    output.queue_frames = ifx options.queue_frames > 0 then options.queue_frames else max(cast(s64) 1, cast(s64) rate / 20);
    output.chunk_frames = ifx options.chunk_frames > 0 then options.chunk_frames else max(cast(s64) 1, cast(s64) rate / 100);
    output.ring = make_ring(ring_frames, channels);
    output.scratch = NewArray(max(output.chunk_frames, output.queue_frames) * channels, s16);

    return output;
}

// Closes the sink (if it has `close`) and frees the buffers.
close_output :: (output: *Audio_Output) {
    if output.sink.close output.sink.close(output.sink.data);

    free_ring(*output.ring);
    array_free(output.scratch);
    output.* = .{};
}

// Appends frames for a caller that is its own producer. Returns the frames taken: fewer than offered
// when the ring is full. Use it from one thread only, the one that is not calling [feed], or the
// same one.
write :: (output: *Audio_Output, samples: [] s16) -> s64 {
    return ring_write(*output.ring, samples);
}

// Moves audio along: fills the ring from the producer, then tops the sink up to its target. Call it
// regularly from the output's thread. While paused it still fills the ring, so [resume] has audio
// ready, but gives the sink nothing.
feed :: (output: *Audio_Output) {
    if output.failed return;

    if output.producer.fill && !output.ended {
        while ring_writable(*output.ring) > 0 {
            want := min(ring_writable(*output.ring), cast(s64) output.chunk_frames);
            got := output.producer.fill(output.producer.data, .{ want * output.channels, output.scratch.data });

            if got < 0 {
                output.failed = true;
                return;
            }

            if got == 0 {
                output.ended = true;
                break;
            }

            ring_write(*output.ring, .{ got * output.channels, output.scratch.data });
        }
    }

    if output.paused return;

    while true {
        room := output.queue_frames - output.sink.queued(output.sink.data);
        if room <= 0 break;

        count := ring_read(*output.ring, .{ min(room, cast(s64) output.chunk_frames) * output.channels, output.scratch.data });
        if count == 0 break;

        if !output.sink.put(output.sink.data, .{ count * output.channels, output.scratch.data }) {
            output.failed = true;
            return;
        }

        output.sent += count;
    }
}

// Stops playing now: the sink is paused before this returns, so nothing already queued is heard.
pause :: (output: *Audio_Output) {
    if output.paused return;

    output.paused = true;
    output.sink.pause(output.sink.data, true);
}

// Plays on from exactly where [pause] stopped.
resume :: (output: *Audio_Output) {
    if !output.paused return;

    output.paused = false;
    output.sink.pause(output.sink.data, false);
    feed(output);
}

is_paused :: (output: *Audio_Output) -> bool {
    return output.paused;
}

// Moves to source frame `frame` (below 0 means 0). The producer repositions first; if it refuses,
// nothing changes and this returns false. Then everything buffered is dropped, in the ring and in the
// sink, and the output refills from the new position before returning, so it plays from there at
// once, or on [resume] if paused. Without a producer the ring is simply emptied, and the caller
// writes frames from `frame` on.
seek :: (output: *Audio_Output, frame: s64) -> bool {
    if output.failed return false;

    target := max(frame, cast(s64) 0);

    if output.producer.seek && !output.producer.seek(output.producer.data, target) return false;

    output.sink.clear(output.sink.data);
    ring_clear(*output.ring);
    output.base = target;
    output.sent = 0;
    output.ended = false;
    feed(output);

    return true;
}

// The source frame being heard: where the last seek started plus what the sink has played since.
// The sink's own buffer is not counted as played.
position :: (output: *Audio_Output) -> s64 {
    played := output.sent - output.sink.queued(output.sink.data);

    return output.base + max(played, cast(s64) 0);
}

// True once the producer has ended and everything it gave has been played.
is_finished :: (output: *Audio_Output) -> bool {
    return output.ended && ring_readable(*output.ring) == 0 && output.sink.queued(output.sink.data) == 0;
}

// True after a sink or producer failure; the output does nothing more until it is closed.
has_failed :: (output: *Audio_Output) -> bool {
    return output.failed;
}

// The most frames the sink holds unplayed.
queued_limit :: (output: *Audio_Output) -> s64 {
    return output.queue_frames;
}

#scope_file
#import "Basic";
#import "Atomics";
