# Changing Iprof_Trace

Notes for changing the code behind [Iprof_Trace](../../../extensions/iprof-trace.md).

- Iprof's private zone and frame code calls a small observer (`observer/module.jai`) with each clock sample it already takes (zone enter, zone exit, frame end). With no recorder attached, that is one null check per call. The hook is private; new public declarations stay in this extension.
- Capture and frame splitting live in `module.jai`, and serialization in `format.jai`. A format change needs a new magic version and round-trip plus malformed-input tests.
- Depends on `Basic`, `File` and `String`. A client imports `Iprof` to produce samples.
- Tests: `jacket test --path stdlib/Extensions/Iprof_Trace`. Adding `--interp --os wasm` checks the portable format; the two tests that produce live clock samples declare `@skip_on(.WASM)`. Keep format-only tests independent of Iprof's clock.
