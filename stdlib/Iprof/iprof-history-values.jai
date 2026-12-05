#scope_module
// How many smoothing speeds a `History_Scalar` keeps.
NUM_SMOOTHING_SLOTS :: 3;
#scope_export

#scope_module
// A smoothed value with its variance and a short history. It holds the same measure at several smoothing speeds.
History_Scalar :: struct {
    values: [NUM_SMOOTHING_SLOTS] float64;
    variances: [NUM_SMOOTHING_SLOTS] float64;
    history: [NUM_FRAME_SLOTS] float;
}
#scope_export

#scope_module
// The smoothing speed `get_value` reads. `set_smoothing` changes it.
slot: s64 = 1;
#scope_export

// Chooses which smoothing speed `get_value` reads: 0 reacts fastest, higher numbers average over more frames.
set_smoothing :: (x: s64) {
    slot = history_slot(x);
}

// Resets the smoothed values and variances to zero.
clear :: (using s: *History_Scalar) {
    assert(s != null);
    for *value: s.values value.* = 0;
    for *moment: s.variances moment.* = 0;
}

// The smoothed value at the speed set with `set_smoothing`.
// Sources: [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:28:02], [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:29:12], [@jblow-2016-03-04-demo-code-modification, 1:20:42]
get_value :: (using s: *History_Scalar) -> float64 {
    assert(s != null);
    return s.values[history_slot(slot)];
}

#scope_file
#import "Basic";

history_slot :: (requested: s64) -> s64 {
    if requested < 0 return 0;
    if requested >= NUM_SMOOTHING_SLOTS return NUM_SMOOTHING_SLOTS - 1;
    return requested;
}
