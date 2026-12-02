# Performance_Report


## Public declaration inventory

- `get_plugin :: () -> *Plugin`


## Contracts and constraints

This is a metaprogram plugin that requests compiler timing, `#run`, polymorph, and bytecode reports, buffers a textual summary, and writes it when compilation completes. It may emit a diagnostic if the compiler did not provide the report message or another plugin disabled the relevant flags. It reports compiler measurements, not runtime profiling data.
