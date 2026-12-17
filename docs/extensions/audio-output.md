# Audio_Output and Audio_Device

`Extensions/Audio_Output` moves audio from a source to a player with pause and seek that take effect at once. It holds no device, so its logic is tested without hardware. `Extensions/Audio_Device` is a player on SDL3. Both are `@experimental`. The [music player](../maintainers/tools/dogfood.md) uses them.

```jai
Out :: #import "Extensions/Audio_Output";
Dev :: #import "Extensions/Audio_Device";

device: Dev.Audio_Device;                      // keep it at one address while open
producer := Out.Audio_Producer.{ data, fill, seek_to };
if Dev.open_device(*device, 44100, 2, producer) {
    defer Dev.close_device(*device);
    while playing {
        Out.feed(*device.output);              // every few milliseconds
        heard := Out.position(*device.output); // frames
    }
    Out.pause(*device.output);                 // silent before it returns
    Out.seek(*device.output, 44100 * 30);      // old audio is dropped, not played out
    Out.resume(*device.output);
}
```

## How it works

- A producer is `fill` (writes whole interleaved `s16` frames and returns how many; 0 at the end, negative on failure) and an optional `seek`. Without a producer, call `write` yourself.
- `feed` keeps a ring ahead of the sink (a fifth of a second by default) and keeps at most 50 ms in the sink. That small queue is all a pause or seek has to throw away.
- `pause` pauses the sink before it returns. `resume` carries on from the same frame.
- `seek` asks the producer to move first. If it refuses, nothing changes. Otherwise the ring and the sink are cleared and refilled before it returns. It works while paused.
- `position` is the source frame being heard, not the frame last queued. `is_finished` is true once the producer has ended and everything it gave was played.
- The ring (`Audio_Ring`) is safe between one writing and one reading thread. An `Audio_Output` itself belongs to one thread.
- `Audio_Sink` is the interface to a player: `put`, `queued`, `clear`, `pause` and `close`. Write one to use another backend or a test double.

## Testing

The buffer logic is tested with a fake sink. The device tests run against SDL's `dummy` audio driver, so they check the SDL calls and the position and pause behaviour, not sound from real hardware.
