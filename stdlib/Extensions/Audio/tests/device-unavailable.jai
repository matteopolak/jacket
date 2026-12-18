// test: skip_on(.ANDROID, .WASM, reason = "SDL3 is built for x64 and arm64 desktops only")
// Ours: the SDL device on a machine with no usable audio driver. Opening fails with a reason, leaves
// nothing to release, and closing afterwards is safe, as on a host with no sound output.
#import "Basic";
#import "Extensions/SDL3";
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

    // Arguments that can never open are refused before SDL is asked.
    assert(!open_device(*device, 0, 2, .{ null, fill, null }));
    assert(!open_device(*device, 48000, 0, .{ null, fill, null }));
    close_device(*device);

    print("ok\n");
}

//= exit 0
