#scope_module
// The vertical scale the overlay's graphs are drawn at, and how fast it eases toward a new target.
#if USE_GRAPHICS Graph_Scaling :: struct {
    target: s64;
    current: float;
    ease: float;
    output_factor: float64;
    SCALE_MAX :: 16;
}
#scope_export

// Where a graph sits on screen: origin and size.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:19:31]
GraphLocation :: struct {
    x0, y0: float;
    sx, sy: float;
}

#scope_module
// How many of the first updates are discarded while the clock calibrates.
NUM_THROWAWAY_UPDATES :: 3;
#scope_export
#scope_module
// The frame time in seconds assumed before a frame has been measured.
FRAME_TIME_INITIAL :: 0.001;
#scope_export

#scope_module
// Canonical module storage, shared by clients and loaded implementation files.
current_graph_window_selected_sample := -1;
#scope_export
#scope_module
// The report row the cursor is on. It is clamped to the rows of the report when the report is
// built.
cursor: s64;
#scope_export
#scope_module
// How many frames back the report looks. 0 is the current frame.
display_frame: s64;
#scope_export
// What the report shows for each zone.
displayed_quantity := Report_Mode.SELF_TIME;
#scope_module
// The smoothed time of a whole frame.
frame_time: History_Scalar;
#scope_export
#scope_module
// The size the profile graph is growing or shrinking toward.
graph_bigness_t_target: float;
#scope_export
#scope_module
// The next slot of the frame history to write.
history_index: s64;
#scope_export
#scope_module
// Whether the code that finishes profiling has been added to the program.
injected_final_profiling_code := false;
#scope_export
// Whether the program's entry point was instrumented.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 2:07:25]
instrumented_entry_point := false;
#scope_module
// The clock reading at the latest update, in integer timestamps.
last_integer_timestamp: s64;
#scope_export
// The time of the latest update, in seconds.
// Sources: [@jblow-stream-2023-01-31-double-tap-ez-clap, 2:48:28], [@jblow-stream-2022-03-14-ui-situation, 1:27:44], [@jblow-stream-2022-03-13-ui-situation, 0:08:58]
last_update_time: float64;
#scope_module
// The zone under the cursor once the report is rebuilt. `zone_under_cursor` takes it over.
next_zone_under_cursor: *Zone;
#scope_export
#scope_module
// How many zones the report lists.
num_active_zones: s64;
#scope_export
#scope_module
// Whether the profile is paused.
paused := false;
#scope_export
#scope_module
// The weight each smoothing speed gives to a new frame.
precomputed_factors: [NUM_SMOOTHING_SLOTS] float64;
#scope_export
#scope_module
// The self time of all zones in the frame being measured, in ticks.
prof_sum: s64;
#scope_export
#scope_module
// Whether the clock rate varies enough that timings are unreliable.
speedstep_warning: bool;
#scope_export
#scope_module
// How many seconds each smoothing speed takes to reach 90 percent of a new value.
times_to_reach_90_percent: [NUM_SMOOTHING_SLOTS] float64;
#scope_export
// Whether the report is to move the cursor to `next_zone_under_cursor`.
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:26:42]
update_cursor := false;
#scope_module
// How many updates have run.
update_index: s64;
#scope_export
// What is known about each instrumented zone.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 1:59:59]
zone_infos: [..] Zone_Info;
// The zone the cursor is on.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:27:26]
zone_under_cursor: *Zone;

// Picks what the report and overlay show for each zone.
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// main :: () {
//     set_report_mode(.HIERARCHICAL_TIME);
//     assert(displayed_quantity == .HIERARCHICAL_TIME);
// }
// ```
// Sources: [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:08:35], [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:37:59]
set_report_mode :: (desired: Report_Mode) {
    displayed_quantity = desired;
}
