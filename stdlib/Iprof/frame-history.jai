// Folds `new_value` into a smoothed value, one factor per smoothing speed.
// Sources: [@c4llv07e/jai_projects, graph.jai:294]
update :: (s: *Smoothed_Value, new_value: float64, k_array: [] float64) {
    assert(s != null && k_array.count == SMOOTHING_SPEEDS);

    for k, i: k_array {
        assert(k >= 0 && k <= 1, "Iprof: smoothing factor outside [0,1]");
        s.variances[i] = k * s.variances[i] + (1 - k) * new_value * new_value;
        s.values[i] = k * s.values[i] + (1 - k) * new_value;
    }

    #if DO_HISTORY s.history[write_index] = cast(float) new_value;
}

// Files a node's totals for the frame into its smoothed history.
// Sources: [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 0:54:02], [@jblow-2023-05-09-improving-invaders, 0:04:23], [@jblow-stream-2021-11-24-make-bananas-run-again-sorry-fake, 0:18:40]
update_history :: (c: *Call_Node) {
    assert(c != null && c.zone != null);

    if !c.profile_tracker_data_record {
        push_allocator(profile_owner);
        c.profile_tracker_data_record = cast(*Zone_Timing_Record) Profile_Pool.get(*profile_pool, size_of(Zone_Timing_Record));
        assert(c.profile_tracker_data_record != null, "Iprof: tracker pool allocation failed");
        c.profile_tracker_data_record.* = .{};
    }

    tracker := c.profile_tracker_data_record;

    if update_count < WARMUP_UPDATES {
        seed_value(*tracker.self_time, cast(float64) c.total_self_ticks * seconds_per_tick);
        seed_value(*tracker.hierarchical_time, cast(float64) c.total_hier_ticks * seconds_per_tick);
        seed_value(*tracker.entry_count, cast(float64) c.total_entry_count);
    } else {
        update(*tracker.self_time, cast(float64) c.total_self_ticks * seconds_per_tick, smoothing_weights);
        update(*tracker.hierarchical_time, cast(float64) c.total_hier_ticks * seconds_per_tick, smoothing_weights);
        update(*tracker.entry_count, cast(float64) c.total_entry_count, smoothing_weights);
    }

    tracker.max_recursion = max(tracker.max_recursion, cast(s64) c.recursion_depth);
}

// Ends the current frame. Call it once per frame, outside every zone you opened with `zone_begin`.
// The frame's times are filed in the history and the counters start again at zero, so the
// report then shows this frame and the smoothed past. With `record_data` false the clocks are
// read but the history is left alone, as when a frame should not count (a paused game).
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// main :: () {
//     zones[0].name = "frame";
//     zones[0].initted = true;
//
//     for 1..5 {
//         zone_begin(0);
//         zone_end();
//         update(true);
//     }
//     assert(create_report().records.count == 1);
// }
// ```
// Sources: [@c4llv07e/jai_projects, graph.jai:294]
update :: (record_data: bool) {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    prepare_frame_state();
    now := profile_now();

    assert(now >= last_update_tick && open_node != null);
    open_node.total_self_ticks += now - open_node.t_self_start;
    open_node.t_self_start = now;

    for *activation: profile_activations {
        if it_index >= profile_activation_count break;
        activation.node.total_hier_ticks += now - activation.hierarchical_start;
        activation.hierarchical_start = now;
    }

    for c: zone_hash if c c.total_hier_ticks = 0;

    each_node(add_to_ancestors);
    frame_self_ticks = 0;
    each_node(add_self_ticks);
    elapsed := cast(float64) (now - last_update_tick) * profile_nominal_seconds;
    // The clock counted this much over the same stretch. Time spent in no zone is part of both.
    counter_delta := now - last_update_tick;

    if elapsed > 0 {
        rate := cast(float64) counter_delta / elapsed;
        if profile_calibration_count < WARMUP_UPDATES seed_value(*ticks_per_second, rate);
        else update(*ticks_per_second, rate, smoothing_weights);

        seconds_per_tick = 1 / get_value(*ticks_per_second);
        clock_unstable = spread_ratio(ticks_per_second.variances[1], ticks_per_second.values[1]) > CLOCK_DRIFT_LIMIT;
    }

    profile_calibration_count += 1;
    last_update_tick = now;
    last_update_time = cast(float64) now * profile_nominal_seconds;

    if record_data && !recording_paused {
        Profile_Trace.emit(2, "", now, profile_nominal_seconds);

        for response, i: settle_seconds {
            smoothing_weights[i] = ifx update_count < WARMUP_UPDATES then 0 else Profile_Math.pow(0.1, elapsed / response);
        }

        if update_count < WARMUP_UPDATES seed_value(*frame_seconds, elapsed);
        else update(*frame_seconds, elapsed, smoothing_weights);

        each_node(update_history);
        profile_write_zone_history();
        update_count += 1;
        write_index = (write_index + 1) % HISTORY_FRAMES;
    }

    each_node(reset_node_totals);
    reset_node_totals(*root_node);
}

#scope_module
#import "Basic";
Profile_Math :: #import "Math";

profile_highlevel_ready: bool;
profile_nominal_seconds: float64;
profile_calibration_count: s64;

profile_write_zone_history :: () {
    #if DO_HISTORY {
        for c: zone_hash if c && c.zone {
            c.zone.history_self.values[write_index] = 0;
            c.zone.history_hier.values[write_index] = 0;
            c.zone.history_calls.values[write_index] = 0;
        }

        for c: zone_hash if c && c.zone && c.profile_tracker_data_record {
            t := c.profile_tracker_data_record;
            c.zone.history_self.values[write_index] += t.self_time.history[write_index];
            c.zone.history_hier.values[write_index] += t.hierarchical_time.history[write_index];
            c.zone.history_calls.values[write_index] += t.entry_count.history[write_index];
        }
    }
}

profile_history_value :: (s: *Smoothed_Value) -> float64 {
    if frames_back == 0 return get_value(s);
    position := (write_index + HISTORY_FRAMES - 1 - frames_back) % HISTORY_FRAMES;
    return cast(float64) s.history[position];
}
