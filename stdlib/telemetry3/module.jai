// Bindings to RAD Telemetry, a profiler for zones, plots and messages.
//
// Unless `ENABLED` is on and the target is Windows, every `telemetry_*` procedure does nothing and
// [telemetry_enabled] returns false.

#module_parameters(
    // Turns telemetry on, on Windows. Off, the procedures do nothing.
    ENABLED := false
);

#load "declarations.jai";
