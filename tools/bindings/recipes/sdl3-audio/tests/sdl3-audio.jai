// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3` recipe: the SDL3
// backend of Extensions/Audio. The device path against SDL's `dummy` audio driver, which accepts frames like a device and plays
// them in real time without hardware. It checks that pause and seek reach the stream and that the
// position follows what the stream has played; waits are bounded loops, not measurements.
#import "Basic";
#import "Extensions/Bindings/SDL3";
#import "Extensions/Audio"(SDL3 = true);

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
    // Pick the driver that needs no hardware before SDL starts.
    assert(SDL_SetHint(SDL_HINT_AUDIO_DRIVER, "dummy"));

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
