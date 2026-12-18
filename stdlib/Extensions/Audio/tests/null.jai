// test: only(.LINUX)
// The native device path against ALSA's `null` device, which accepts frames like a device and plays
// them in real time without hardware. It checks that pause and seek reach the stream and that the
// position follows what the stream has played; waits are bounded loops, not measurements.
#import "Basic";
#import "Extensions/Audio";

libc :: #system_library "libc";
setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign libc;

Ramp :: struct {
    next: s64;
}

fill :: (data: *void, out: [] s16) -> s64 {
    ramp := cast(*Ramp) data;

    for f: 0..out.count / 2 - 1 {
        out[f * 2] = cast,trunc(s16) (ramp.next + f);
        out[f * 2 + 1] = cast,trunc(s16) (ramp.next + f);
    }

    ramp.next += out.count / 2;

    return out.count / 2;
}

seek_to :: (data: *void, frame: s64) -> bool {
    (cast(*Ramp) data).next = frame;

    return true;
}

// Updates until `done` holds or `tries` pass (each try sleeps two milliseconds).
wait :: (device: *Audio_Device, tries: s64, done: (output: *Audio_Output) -> bool) -> bool {
    for 0..tries {
        feed(*device.output);
        if done(*device.output) return true;

        sleep_milliseconds(2);
    }

    return false;
}

main :: () {
    // A device that needs no hardware, named before the device opens.
    assert(setenv("JAI_AUDIO_ALSA_DEVICE", "null", 1) == 0);

    ramp: Ramp;
    device: Audio_Device;

    assert(open_device(*device, 48000, 2, .{ *ramp, fill, seek_to }));
    defer close_device(*device);

    // Frames start flowing and the position follows the frames played.
    assert(wait(*device, 2000, (output: *Audio_Output) -> bool {
        return position(output) > 0;
    }));

    pause(*device.output);
    feed(*device.output);
    frozen := position(*device.output);

    for 0..20 {
        feed(*device.output);
        sleep_milliseconds(2);
    }

    assert(position(*device.output) == frozen);

    // Seeking while paused moves the position at once, with nothing from before it left in the stream.
    assert(seek(*device.output, 100000));
    assert(position(*device.output) == 100000);
    assert(is_paused(*device.output));

    resume(*device.output);
    assert(wait(*device, 2000, (output: *Audio_Output) -> bool {
        return position(output) > 100000;
    }));
    assert(position(*device.output) < 100000 + 48000);

    print("ok\n");
}

//= exit 0
