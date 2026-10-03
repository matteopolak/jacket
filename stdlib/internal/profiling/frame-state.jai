#scope_module

// Frame history, smoothing and report state that Iprof's update, report and overlay code share.

// The frame time in seconds assumed before a frame has been measured.
FIRST_FRAME_SECONDS :: 0.001;

// How many of the first updates are discarded while the clock calibrates.
WARMUP_UPDATES :: 3;

// How many frames of history are kept.
HISTORY_FRAMES :: 128;

// How many smoothing speeds a `Smoothed_Value` keeps.
SMOOTHING_SPEEDS :: 3;

// A smoothed value with its variance and a short history. It holds the same measure at several smoothing speeds.
Smoothed_Value :: struct {
    values: [SMOOTHING_SPEEDS] float64;
    variances: [SMOOTHING_SPEEDS] float64;
    history: [HISTORY_FRAMES] float;
}

// The last `HISTORY_FRAMES` values of one zone quantity, for the overlay's graph.
#if DO_HISTORY Zone_Series :: struct {
    values: [HISTORY_FRAMES] float32;
}

// One zone's line in a report: its name, self and hierarchical time in seconds, and its call count.
Report_Line :: struct {
    indent: s64;
    name: string;
    number: s64;
    prefix: u8;
    value_flag: s64;
    self_time: float64;
    hier_time: float64;
    calls: float64;
    #overlay (self_time) array_aliased_values: [3] float64;
    heat: float64;
    zone: *Zone;
}

// The vertical scale the overlay's graphs are drawn at, and how fast it eases toward a new target.
#if USE_GRAPHICS Graph_Zoom :: struct {
    target: s64;
    current: float;
    ease: float;
    output_factor: float64;
    SCALE_MAX :: 16;
}

// Canonical module storage, shared by clients and loaded implementation files.
hovered_graph_sample := -1;

// The report row the cursor is on. It is clamped to the rows of the report when the report is
// built.
row_cursor: s64;

// How many frames back the report looks. 0 is the current frame.
frames_back: s64;

// What the report shows for each zone.
shown_quantity := Report_Mode.SELF_TIME;

// The smoothed time of a whole frame.
frame_seconds: Smoothed_Value;

// The size the profile graph is growing or shrinking toward.
graph_size_target: float;

// The next slot of the frame history to write.
write_index: s64;

// The clock reading at the latest update, in integer timestamps.
last_update_tick: s64;

// The zone under the cursor once the report is rebuilt. `zone_under_cursor` takes it over.
pending_cursor_zone: *Zone;

// Whether the profile is paused.
recording_paused := false;

// The weight each smoothing speed gives to a new frame.
smoothing_weights: [SMOOTHING_SPEEDS] float64;

// The self time of all zones in the frame being measured, in ticks.
frame_self_ticks: s64;

// Whether the clock rate varies enough that timings are unreliable.
clock_unstable: bool;

// How many seconds each smoothing speed takes to reach 90 percent of a new value.
settle_seconds: [SMOOTHING_SPEEDS] float64;

// How many updates have run.
update_count: s64;

// The smoothing speed `get_value` reads. `choose_smoothing` changes it.
smoothing_speed: s64 = 1;

// How far the clock rate may vary between updates, as a fraction, before `clock_unstable` is
// set.
CLOCK_DRIFT_LIMIT: float64 = 0.08;

// Sets up the frame history and the report state once. `update` and `create_report` call it first.
prepare_frame_state :: () {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if profile_highlevel_ready return;

    init_runtime();
    push_allocator(profile_owner);
    settle_seconds = .[0.1, 0.8, 2.5];
    seed_value(*frame_seconds, FIRST_FRAME_SECONDS);

    profile_highlevel_ready = true;
}

// Sets every smoothing speed of a value at once, so it starts at `new_value` instead of easing in.
seed_value :: (s: *Smoothed_Value, new_value: float64) {
    assert(s != null);
    for *value: s.values value.* = new_value;
    for *moment: s.variances moment.* = new_value * new_value;
    #if DO_HISTORY s.history[write_index] = cast(float) new_value;
}

// Zeroes a node's totals for the next frame.
reset_node_totals :: (c: *Call_Node) {
    assert(c != null);
    c.total_self_ticks = 0;
    c.total_hier_ticks = 0;
    c.total_entry_count = 0;
}

// Adds a node's self time to the frame total.
add_self_ticks :: (c: *Call_Node) {
    assert(c != null && c.total_self_ticks >= 0);
    frame_self_ticks += c.total_self_ticks;
}

// How uneven a value is over time, from 0 (steady) to 1 (jumpy), as its spread relative to its mean.
spread_ratio :: (variance: float64, value: float64) -> float64 {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    NEGLIGIBLE_VALUE :: 0.000000001;

    if Profile_Math.abs(value) < NEGLIGIBLE_VALUE return 0;

    variance = max(cast(float64) 0, variance - value * value);
    ratio := Profile_Math.sqrt(variance) / Profile_Math.abs(value);

    return min(cast(float64) 1, ratio);
}

// Whether the zone of `ancestor` is open again between `node` and `ancestor` (`ancestor` itself not counted).
open_between :: (node: *Call_Node, ancestor: *Call_Node) -> bool {
    probe := node;

    while probe != ancestor {
        if probe.zone == ancestor.zone return true;
        probe = probe.parent;
    }

    return false;
}

// Adds a node's self time to the hierarchical time of each ancestor. A zone that is open several
// times in a row is only credited once.
add_to_ancestors :: (node: *Call_Node) {
    assert(node != null);
    ancestor := node;

    while ancestor && ancestor.zone {
        if !open_between(node, ancestor) ancestor.total_hier_ticks += node.total_self_ticks;
        ancestor = ancestor.parent;
    }
}

// Adds a node's figures into its zone's row of the report.
add_zone_figures :: (c: *Call_Node) {
    assert(c != null && c.zone != null);
    if !c.profile_tracker_data_record || !c.zone.highlevel return;

    tracker := c.profile_tracker_data_record;
    row := c.zone.highlevel;
    row.self_time += 1000 * profile_history_value(*tracker.self_time);
    row.hier_time += 1000 * profile_history_value(*tracker.hierarchical_time);
    row.calls += profile_history_value(*tracker.entry_count);
    row.heat = max(row.heat, spread_ratio(tracker.self_time.variances[clamp(smoothing_speed, cast(s64) 0, cast(s64) SMOOTHING_SPEEDS - 1)], get_value(*tracker.self_time)));
}

// Adds a node's figures into the rows of the expanded call graph view.
add_graph_figures :: (c: *Call_Node) {
    assert(c != null);
    profile_add_graph(c);
}

// The figure a report column sorts by: the three times and counts, then the heat.
column_value :: (row: Report_Line, column: s64) -> float64 {
    assert(column >= 0 && column < NUM_VALUES);
    return ifx column == 3 then row.heat else row.array_aliased_values[column];
}

// Orders two rows by a report column, largest first. Equal figures go by shorter name, then by bytes.
compare_by_column :: (p: Report_Line, q: Report_Line, column: s64) -> s64 {
    first := column_value(p, column);
    second := column_value(q, column);

    if first > second return -1;
    if first < second return 1;
    if p.name.count != q.name.count return ifx p.name.count < q.name.count then -1 else 1;

    for 0..p.name.count - 1 {
        if it >= p.name.count break;
        if p.name[it] != q.name[it] return ifx p.name[it] < q.name[it] then -1 else 1;
    }

    return 0;
}

// Orders rows of the expanded call graph view.
compare_graph_lines :: (a: Report_Line, b: Report_Line) -> s64 {
    a_group := profile_row_group(a);
    b_group := profile_row_group(b);

    if a_group < b_group return -1;
    if a_group > b_group return 1;
    // jailint: allow(float_equality): a sort comparator: ties are exact
    if a.hier_time == b.hier_time return 0;
    if a_group == 0 return ifx a.hier_time < b.hier_time then -1 else 1;

    return ifx a.hier_time > b.hier_time then -1 else 1;
}

// Shows the frame `num` frames back in the history, clamped to the history's length.
show_frames_back :: (num: s64) {
    frames_back = clamp(num, cast(s64) 0, cast(s64) HISTORY_FRAMES - 1);
}

// Chooses which smoothing speed `get_value` reads: 0 reacts fastest, higher numbers average over more frames.
choose_smoothing :: (x: s64) {
    smoothing_speed = clamp_speed(x);
}

// The nearest smoothing speed that exists.
clamp_speed :: (requested: s64) -> s64 {
    if requested < 0 return 0;
    if requested >= SMOOTHING_SPEEDS return SMOOTHING_SPEEDS - 1;
    return requested;
}

#scope_file
#import "Basic";
