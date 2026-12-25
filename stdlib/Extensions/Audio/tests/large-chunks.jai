// test: only(.LINUX)
// Ours: chunk and queue sizes larger than one buffer of the system's output are cut to what it takes, instead of the
// first put failing the output. Against ALSA's `null` device.
#import "Basic";
#import "Extensions/Audio";

libc :: #system_library "libc";
setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign libc;

fill :: (data: *void, out: [] s16) -> s64 {
    for *out it.* = 0;

    return out.count / 2;
}

main :: () {
    setenv("JAI_AUDIO_ALSA_DEVICE", "null", 1);

    device: Audio_Device;

    assert(open_device(*device, 48000, 2, .{ null, fill, null }, .{ ring_frames = 200000, queue_frames = 100000, chunk_frames = 100000 }));
    defer close_device(*device);

    for 0..20 {
        feed(*device.output);
        sleep_milliseconds(2);
    }

    assert(!has_failed(*device.output));
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
