// test: only(.MACOS,.WINDOWS)
// Ours: the Audio_Device on the system's own audio API (CoreAudio, WASAPI). Opens the default output, plays 0.3 s
// of a quiet tone, counts what the producer was asked for, and checks that closing frees everything. A host with no
// output device reports it through `error` and the test passes, as Sound_Player's device tests do; waits are bounded.
#import "Basic";
#import "Math";
CT :: #import "Extensions/Testing";
#import "Extensions/Audio";

RATE :: 48000;
TONE_FRAMES :: RATE * 3 / 10;

Tone :: struct {
    next: s64;
    calls: s64;
    frames: s64;
    largest_request: s64;
}

fill :: (data: *void, out: [] s16) -> s64 {
    tone := cast(*Tone) data;
    request := out.count / 2;

    tone.calls += 1;
    tone.largest_request = max(tone.largest_request, request);

    count := min(request, TONE_FRAMES - tone.frames);

    for f: 0..count - 1 {
        sample := cast(s16) (2000 * sin(2 * PI * 440 * cast(float64) (tone.next + f) / RATE));

        out[f * 2] = sample;
        out[f * 2 + 1] = sample;
    }

    tone.next += count;
    tone.frames += count;

    return count;
}

play_tone :: (device: *Audio_Device) {
    // The producer ends after 0.3 s; the output is finished once the device has played it all.
    for 0..3000 {
        feed(*device.output);

        if is_finished(*device.output) break;

        sleep_milliseconds(2);
    }
}

main :: () {
    // Arguments the device cannot take fail with a reason, and a failed open closes safely.
    bad: Audio_Device;

    assert(!open_device(*bad, 0, 2, .{}) && bad.error.count > 0);
    assert(!open_device(*bad, RATE, 9, .{}) && bad.error.count > 0);
    close_device(*bad);
    close_device(*bad);

    tally: CT.Tally;
    tone: Tone;
    played: s64;
    opened: bool;

    {
        push_allocator(CT.tally_proc, *tally);

        device: Audio_Device;

        opened = open_device(*device, RATE, 2, .{ *tone, fill, null });

        if opened {
            assert(device.channels == 2 && device.error.count == 0);

            play_tone(*device);
            played = position(*device.output);

            assert(!has_failed(*device.output));

            // Closing with frames still queued, then closing again, is safe.
            close_device(*device);
            close_device(*device);
        } else {
            assert(device.error.count > 0 && device.error_code != 0);
            close_device(*device);
        }
    }

    assert(tally.outstanding == 0);

    if !opened {
        print("native-device-unavailable\nok\n");
        return;
    }

    // The producer is asked for at most one 10 ms chunk at a time, and for every frame of the tone.
    CHUNK :: RATE / 100;

    assert(tone.frames == TONE_FRAMES);
    assert(tone.largest_request <= CHUNK);
    assert(tone.calls >= (TONE_FRAMES + CHUNK - 1) / CHUNK);

    // Everything played was produced, and the device played something.
    assert(played > 0 && played <= TONE_FRAMES);

    print("ok\n");
}

//= exit 0
