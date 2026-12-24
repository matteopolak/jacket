// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3` recipe: the SDL
// device of Extensions/Audio on a machine with no usable audio driver. Opening fails with a reason, leaves
// nothing to release, and closing afterwards is safe, as on a host with no sound output.
#import "Basic";
#import "Extensions/Bindings/SDL3";
#import "Extensions/Audio"(SDL3 = true);

fill :: (data: *void, out: [] s16) -> s64 {
    return 0;
}

main :: () {
    // A driver name SDL does not have: starting its audio subsystem fails as it does with no device.
    assert(SDL_SetHint(SDL_HINT_AUDIO_DRIVER, "no-such-audio-driver"));

    device: Audio_Device;

    for 0..1 {
        assert(!open_device(*device, 48000, 2, .{ null, fill, null }));
        assert(device.error.count > 0);
        assert(device.stream == null && !device.audio_started);
        close_device(*device);
    }

    // SDL's audio starts, and it has no device of so many channels. The reason outlasts closing SDL's audio again.
    assert(SDL_SetHint(SDL_HINT_AUDIO_DRIVER, "dummy"));

    for 0..1 {
        SDL_ClearError();
        assert(!open_device(*device, 48000, 100, .{ null, fill, null }));
        assert(device.error.count > 0);
        assert(device.stream == null && !device.audio_started && SDL_WasInit(SDL_INIT_AUDIO) == 0);
        close_device(*device);
    }

    // Arguments that can never open are refused before SDL is asked.
    assert(!open_device(*device, 0, 2, .{ null, fill, null }));
    assert(!open_device(*device, 48000, 0, .{ null, fill, null }));
    close_device(*device);

    print("ok\n");
}

//= exit 0
