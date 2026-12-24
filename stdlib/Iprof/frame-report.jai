// Builds a report of the frames recorded by `update`: one row per zone, in the current
// `Report_Mode`. The report lives in temporary storage, so print or save it before the next
// `reset_temporary_storage`. Rows of zones that were never called, or never `initted` in manual
// mode, are left out when printed.
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// main :: () {
//     zones[0].name = "work";
//     zones[0].initted = true;
//     zone_begin(0);
//     zone_end();
//     update(true);
//
//     report := create_report();
//     assert(report.records.count == 1);
//     assert(report.records[0].name == "work");
// }
// ```
// Sources: [@c4llv07e/jai_projects, graph.jai:367]
create_report :: () -> *Report {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    prepare_frame_state();
    push_allocator(temporary_allocator);
    // jailint: allow(temp_storage_escape): this module cache shares the report's documented temporary-storage lifetime.
    profile_report = New(Report);
    for c: zone_hash if c && c.zone c.zone.highlevel = null;

    array_resize(*profile_report.records, table_used * 3);
    profile_report.records.count = 0;
    average := get_value(*frame_seconds);

    // jailint: allow(temp_storage_escape): the entire report explicitly lives only until reset_temporary_storage.
    profile_report.title = tprint("% ms/frame (% FPS)", average * 1000, ifx average > 0 then 1 / average else 0.0);
    profile_report.title_right = ifx frames_back == 0 then "current frame" else tprint("% frames ago", frames_back);
    profile_report.header = .["", "self (ms)", "hier (ms)", "calls", "heat"];
    profile_report.hilit_header = cast(s32) (profile_report_slot() + 1);

    if shown_quantity == .CALL_GRAPH {
        if !zone_under_cursor {
            for c: zone_hash if c && c.zone {
                zone_under_cursor = c.zone;
                break;
            }
        }

        for c: zone_hash if c && c.zone {
            existing := false;

            for row: profile_report.records if row.zone == c.zone {
                existing = true;
                break;
            }

            if existing continue;

            array_add(*profile_report.records, Report_Line.{ name = c.zone.name, zone = c.zone, prefix = #char "<" });
            array_add(*profile_report.records, Report_Line.{ name = c.zone.name, zone = c.zone, prefix = #char ">", indent = 1 });
            array_add(*profile_report.records, Report_Line.{ name = c.zone.name, zone = c.zone, prefix = #char "-" });
        }

        each_node(add_graph_figures);
        output: s64;

        for row: profile_report.records if profile_report_visible(row) {
            profile_report.records[output] = row;
            output += 1;
        }

        profile_report.records.count = output;

        for i: 1..output - 1 {
            j := i;
            while j > 0 && compare_graph_lines(profile_report.records[j], profile_report.records[j - 1]) < 0 {
                swap := profile_report.records[j];
                profile_report.records[j] = profile_report.records[j - 1];
                profile_report.records[j - 1] = swap;
                j -= 1;
            }
        }
    } else {
        for c: zone_hash if c && c.zone && !c.zone.highlevel {
            array_add(*profile_report.records, Report_Line.{ name = c.zone.name, zone = c.zone });
            c.zone.highlevel = *profile_report.records[profile_report.records.count - 1];
        }

        each_node(add_zone_figures);
        output: s64;

        for row: profile_report.records {
            if !profile_report_visible(row) continue;
            profile_report.records[output] = row;
            output += 1;
        }

        profile_report.records.count = output;

        for i: 1..output - 1 {
            j := i;
            while j > 0 && compare_by_column(profile_report.records[j], profile_report.records[j - 1], profile_report_slot()) < 0 {
                temp := profile_report.records[j];
                profile_report.records[j] = profile_report.records[j - 1];
                profile_report.records[j - 1] = temp;
                j -= 1;
            }
        }
    }

    for c: zone_hash if c && c.zone c.zone.highlevel = null;

    for *row, i: profile_report.records {
        row.number = i + 1;
        if !row.zone.highlevel row.zone.highlevel = row;
    }

    // `select_parent` asks for the cursor on its zone, wherever this report put that zone's own row.
    if update_cursor {
        for row, i: profile_report.records if row.zone == pending_cursor_zone && row.prefix == #char "-" {
            row_cursor = i;
            break;
        }

        update_cursor = false;
    }

    row_cursor = max(cast(s64) 0, min(row_cursor, profile_report.records.count - 1));
    pending_cursor_zone = ifx profile_report.records.count > 0 then profile_report.records[row_cursor].zone else null;
    profile_report.hilight = row_cursor;

    return profile_report;
}

// Moves the overlay's highlighted row to row `num`.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:07:43], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:37:27], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 1:02:01]
set_cursor :: (num: s64) {
    row_cursor = num;
}

// Moves the highlighted row by `num` rows. The cursor is clamped when the report is built.
// Sources: [@c4llv07e/jai_projects, graph.jai:330]
move_cursor :: (num: s64) {
    if num > 0 && row_cursor > 0x7fffffffffffffff - num row_cursor = 0x7fffffffffffffff;
    else if num < 0 && row_cursor < (-0x7fffffffffffffff - 1) - num row_cursor = -0x7fffffffffffffff - 1;
    else row_cursor += num;
}

// Opens the call graph of the zone under the cursor.
// Sources: [@c4llv07e/jai_projects, graph.jai:337]
select :: () {
    if !profile_report || profile_report.records.count == 0 return;
    index := max(cast(s64) 0, min(row_cursor, profile_report.records.count - 1));
    zone_under_cursor = profile_report.records[index].zone;
    shown_quantity = .CALL_GRAPH;
}

// Moves the selection to the parent of the selected zone in the call graph, the one with the most time when
// there are several. It stays where it is on a zone with no parent.
// Sources: [@c4llv07e/jai_projects, graph.jai:335]
select_parent :: () {
    if !profile_report return;

    // The graph lists the parents first, the one with the most time last.
    parent: *Zone;
    for row: profile_report.records if row.prefix == #char "<" && row.zone != zone_under_cursor parent = row.zone;

    if parent {
        zone_under_cursor = parent;
        pending_cursor_zone = parent;
    }

    update_cursor = true;
}

#scope_module
#import "Basic";

profile_report: *Report;

profile_report_slot :: () -> s64 {
    if shown_quantity == .HIERARCHICAL_TIME return 1;
    if shown_quantity == .CALL_COUNT return 2;
    return 0;
}

profile_report_visible :: (row: Report_Line) -> bool {
    if row.calls == 0 return false;
    #if MANUAL_MODE if !row.zone || !row.zone.initted return false;
    return true;
}

profile_row_group :: (row: Report_Line) -> s64 {
    if row.prefix == #char "<" return 0;
    if row.prefix == #char ">" return 1;
    return 2;
}

profile_graph_row :: (zone: *Zone, prefix: u8) -> *Report_Line {
    for *row: profile_report.records if row.zone == zone && row.prefix == prefix return row;
    return null;
}

profile_add_graph :: (c: *Call_Node) {
    if !c.profile_tracker_data_record || !c.zone return;

    tracker := c.profile_tracker_data_record;
    calls := profile_history_value(*tracker.entry_count);
    self_time := 1000 * profile_history_value(*tracker.self_time);
    hierarchical := 1000 * profile_history_value(*tracker.hierarchical_time);

    if c.zone == zone_under_cursor {
        row := profile_graph_row(c.zone, #char "-");
        if row {
            row.self_time += self_time;
            row.hier_time += hierarchical;
            row.calls += calls;
        }

        if c.parent && c.parent.zone {
            parent := profile_graph_row(c.parent.zone, #char "<");
            if parent {
                parent.hier_time += hierarchical;
                parent.calls += calls;
            }
        }
    }

    if c.parent && c.parent.zone == zone_under_cursor {
        child := profile_graph_row(c.zone, #char ">");
        if child {
            child.self_time += self_time;
            child.hier_time += hierarchical;
            child.calls += calls;
        }
    }
}
