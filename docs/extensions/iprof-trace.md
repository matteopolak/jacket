# Iprof_Trace

`Extensions/Iprof_Trace` records what Iprof measures as a timeline, every zone invocation of every frame, nested, in nanoseconds, and saves it in a small binary `.jipt` file that traceview reads. Iprof's own reports don't change. It's `@experimental`.

```jai
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);
#import "Extensions/Iprof_Trace";

main :: () {
    I.zones[0].name = "work";
    I.zones[0].initted = true;

    recorder: Recorder;
    start_capture(*recorder);
    for 1..2 {
        I.zone_begin(0);
        I.zone_begin(0);                // a recursive call stays its own span
        I.zone_end();
        I.zone_end();
        I.update(true);                 // closes a frame
    }
    stop_capture(*recorder);
    assert(save_trace(*recorder.trace, "run.jipt"));
    free_trace(*recorder.trace);

    trace, ok := load_trace("run.jipt");
    defer free_trace(*trace);
    print("% % % %\n", ok, trace.names[0], trace.frames.count, trace.frames[0].spans.count);
}
```

```text
true work 2 2
```

`start_capture` attaches a recorder before zones are opened, copies zone names and records spans in preorder, each with a parent index and a start and duration relative to its frame, and `I.update(true)` closes a frame. Recursive calls stay separate spans, a zone still open at a frame boundary is split across both frames, capture begins at the first sample and paused updates and `update(false)` end no frame. `stop_capture`, with every zone closed, drops the unfinished frame.

The file starts with a magic number that includes the format version, followed by names and frames as little-endian 64-bit fields. `decode_trace` rejects truncated input, bad trees and overflowing durations, and files are capped at 64 MiB.

Use one Iprof instance, one profiling thread and one recorder at a time, keep the `Recorder` at one address while it's attached and keep captures bounded, since storage grows until you stop. Recording and Iprof's reports need its native monotonic clock, which wasm lacks, though reading and validating files works there, including ones recorded natively.
