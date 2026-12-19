// test: only(.MACOS,.WINDOWS)
// Ours: opening the system output either gives a device that plays, or reports that there is none. A host whose default
// output exists but cannot run (a CI runner without audio hardware) must not open and then fail on the first frames.
#import "Basic";
#import "Extensions/Audio";

RATE :: 48000;

Silence :: struct {
    frames: s64;
}

fill :: (data: *void, out: [] s16) -> s64 {
    silence := cast(*Silence) data;
    count := min(cast(s64) (out.count / 2), RATE / 10 - silence.frames);

    for 0..count * 2 - 1 out[it] = 0;

    silence.frames += count;

    return count;
}

main :: () {
    silence: Silence;
    device: Audio_Device;

    if !open_device(*device, RATE, 2, .{ *silence, fill, null }) {
        assert(device.error.count > 0 && device.error_code != 0);
        close_device(*device);
        print("no-device\nok\n");
        return;
    }

    for 0..3000 {
        feed(*device.output);

        assert(!has_failed(*device.output));

        if is_finished(*device.output) break;

        sleep_milliseconds(2);
    }

    assert(silence.frames == RATE / 10);

    close_device(*device);
    print("ok\n");
}

//= exit 0
