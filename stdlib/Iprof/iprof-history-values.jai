// The smoothed value at the profiler's current smoothing speed.
// Sources: [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:28:02], [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:29:12], [@jblow-2016-03-04-demo-code-modification, 1:20:42]
get_value :: (s: *Smoothed_Value) -> float64 {
    assert(s != null);
    return s.values[clamp_speed(smoothing_speed)];
}
