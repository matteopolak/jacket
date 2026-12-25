// Run by tools/bindings/test_audio_host.ts in the browser engine with a fake AudioContext: the page
// side of Extensions/Audio. The program opens a stereo device, writes a ramp of two chunks, and reports
// the queue through pause, resume, clear and close.
#import "Basic";
#import "Extensions/Audio";

main :: () {
    device: Audio_Device;

    if !open_device(*device, 8000, 2, .{ null, null, null }) {
        print("open failed: %\n", device.error);
        return;
    }

    frames: [160 * 2] s16;

    for f: 0..159 {
        frames[f * 2] = cast(s16) (f * 100);
        frames[f * 2 + 1] = cast(s16) (-f * 100);
    }

    sink := device.output.sink;

    write(*device.output, frames);
    feed(*device.output);
    print("queued %\n", sink.queued(sink.data));

    pause(*device.output);
    print("paused queued %\n", sink.queued(sink.data));
    resume(*device.output);
    print("resumed queued %\n", sink.queued(sink.data));

    seek(*device.output, 0);
    print("cleared queued %\n", sink.queued(sink.data));

    close_device(*device);
    print("closed\n");
}
