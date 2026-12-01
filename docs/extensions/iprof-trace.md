# Iprof_Trace

`Extensions/Iprof_Trace` records what Iprof measures as a timeline: every zone invocation per frame, nested, in nanoseconds. It also defines a small binary file format (`.jipt`) to save and load the timeline. Iprof's own reports do not change. The module is `@experimental`. [traceview](../tools/dogfood.md) reads the files.

```jai
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);
#import "Extensions/Iprof_Trace";

recorder: Recorder;
start_capture(*recorder);           // before opening zones
// ... zones as usual; each I.update(true) closes a frame ...
stop_capture(*recorder);            // with every zone closed
save_trace(*recorder.trace, "run.jipt");
free_trace(*recorder.trace);

trace, ok := load_trace("run.jipt");
defer free_trace(*trace);
```

## What is recorded

`start_capture` attaches the recorder. It copies zone names and records spans in preorder. Each span has a parent index, and a start and duration relative to its frame.

- Recursive calls stay separate spans.
- An invocation that is still open at a frame boundary is split across both frames.
- Capture begins at the first sample.
- Paused updates and `update(false)` do not end frames.
- `stop_capture` drops the unfinished frame.

## The file format

`format.jai` writes and validates the file: a magic with the version, then names and frames as little-endian 64-bit fields. `decode_trace` rejects truncated input, bad trees and overflowing durations. Files are capped at 64 MiB.

## Limits

- Use one Iprof instance, one profiling thread and one recorder at a time.
- Keep the `Recorder` at a fixed address while it is attached.
- Capture storage grows until you stop, so keep captures bounded.
- Recording and Iprof reports require Iprof's native monotonic clock. WebAssembly has no capture clock. Trace serialization and validation work on WebAssembly, including files recorded on a native target.

## Changing it

- Iprof's private zone and frame code calls a tiny observer (`observer/module.jai`) with each clock sample it already takes: zone enter, zone exit and frame end. With no recorder attached, that is one null check per call. The hook in Iprof's internals is private. New public declarations stay in this extension.
- Capture and frame splitting live in `module.jai`, and serialization in `format.jai`. A format change needs a new magic version and round-trip plus malformed-input tests.
- Depends on `Basic`, `File` and `String`. A client imports `Iprof` to produce samples.
- Tests: `jacket test --path stdlib/Extensions/Iprof_Trace`.
- `jacket test --path stdlib/Extensions/Iprof_Trace --interp --os wasm` checks the portable format. The two tests that produce live clock samples declare `@skip_on(.WASM)`. Keep format-only tests independent of Iprof's clock.
