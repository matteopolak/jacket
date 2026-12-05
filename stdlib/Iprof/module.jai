// A frame profiler with a text report and an optional overlay.
//
// As a metaprogram plugin (`+Iprof`) it adds zones to your procedures for you. In manual mode
// (`MANUAL_MODE = true`) you name the zones and open and close each one yourself:
//
// 1. Import the module as a client in manual mode. Pass `USE_GRAPHICS = false` to leave out the overlay.
// 2. Call `Prof_init_highlevel()` once.
// 3. Give each zone a slot in `zones` (up to `MAX_PROFILING_ZONES_FOR_MANUAL_MODE`): set its `name` and
//    `initted = true`. A zone that is not initted is refused at run time and left out of reports.
// 4. Wrap the code in `zone_begin(index)` and `zone_end()`. Zones nest, and a zone may nest in itself.
// 5. Call `update(true)` once per frame. It closes the frame and files the times away.
// 6. Read the result with `create_report()`, then `log_text_report(report)` or `save_csv_report(report, path)`.
//
// Zones, the open-zone stack and the history are process globals, so zones cannot be opened from
// several threads.
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// ZONE_FRAME :: 0;
// ZONE_WORK :: 1;
//
// main :: () {
//     Prof_init_highlevel();
//     zones[ZONE_FRAME].name = "frame";
//     zones[ZONE_FRAME].initted = true;
//     zones[ZONE_WORK].name = "work";
//     zones[ZONE_WORK].initted = true;
//
//     for 1..3 {
//         zone_begin(ZONE_FRAME);
//         zone_begin(ZONE_WORK);
//         zone_end();
//         zone_end();
//         update(true);
//     }
//
//     report := create_report();
//     assert(report.records.count == 2);
//     log_text_report(report);
// }
// ```

#module_parameters(
    // `.METAPROGRAM` profiles the program that imports it; `.CLIENT` is for a program that reports to a profiler.
    IMPORT_MODE := Import_Mode.METAPROGRAM,
    // Zones are started and stopped by hand, with no automatic ones.
    MANUAL_MODE := false,
    // Includes the graphical report.
    USE_GRAPHICS := true,
    // Keeps the history of each value across frames.
    DO_HISTORY := true
);

#scope_module
Iprof_Context :: #import "internal/iprof-context";
#scope_export

// How the module is imported. `METAPROGRAM` makes it a plugin that instruments your code; `CLIENT`
// pulls the profiling runtime into the program.
// Sources: [@jblow-stream-2025-04-24-late-night-codeimprovementing, 0:00:24], [@jblow-stream-2023-10-22-delivering-value-people, 0:24:19]
Import_Mode :: enum u8 {
    METAPROGRAM :: 0;
    CLIENT :: 1;
}

// How many value columns a report row has.
// Sources: [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:07:28], [@jblow-2016-03-04-demo-code-modification, 1:20:18]
NUM_VALUES :: 4;
// How many header cells a report has: a name column and the `NUM_VALUES` value columns.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:20:27]
NUM_HEADER :: NUM_VALUES + 1;
#scope_module
// How many frames of history are kept.
NUM_FRAME_SLOTS :: 128;
#scope_export

// What a report shows for each zone: time spent in the zone itself, time including its callees, call
// counts, or the call graph.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 1:59:49]
Report_Mode :: enum u8 {
    SELF_TIME;
    HIERARCHICAL_TIME;
    CALL_COUNT;
    CALL_GRAPH;
}

// The table `create_report` builds: a title, column headers and one `Report_Row` per zone.
// Sources: [@c4llv07e/jai_projects, graph.jai:20]
Report :: struct {
    title: string;
    title_right: string;
    header: [NUM_HEADER] string;
    hilit_header: s32 = 0;
    records: [..] Report_Row;
    hilight: s64;
}

#scope_module
// One zone's line in a report: its name, self and hierarchical time in seconds, and its call count.
Report_Row :: struct {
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
#scope_export

#scope_module
// Where a zone came from in the source, as the plugin records it.
Zone_Info :: struct {
    name: string;
    load: *Iprof_Compiler.Message_File;
    line: s64;
}
#scope_export

#scope_module
// The last `NUM_FRAME_SLOTS` values of one zone quantity, for the overlay's graph.
#if DO_HISTORY Zone_History :: struct {
    values: [NUM_FRAME_SLOTS] float32;
}
#scope_export

// A named piece of code to time. In manual mode, fill `name` and set `initted` in a slot of `zones`.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 2:00:04]
Zone :: struct {
    name: string;
    hash: u64;
    filename: string;
    full_path: string;
    line: s64;
    highlevel: *Report_Row;
    #if DO_HISTORY {
        history_self: Zone_History;
        history_hier: Zone_History;
        history_calls: Zone_History;
    }
    visited := false;
    initted := false;
}

#load "iprof-report.jai";
#load "iprof-history-values.jai";
#load "iprof-public-state.jai";
#load "iprof-stack-inspection.jai";
#load "runtime-clock.jai";
#load "runtime-zones.jai";
#load "client-setup.jai";

#load "runtime-traversal.jai";
#load "frame-history.jai";
#load "frame-report.jai";
#load "automatic-zones.jai";
#if IMPORT_MODE == .METAPROGRAM #load "instrumentation.jai";
#if USE_GRAPHICS #load "graphics.jai";

#scope_file
Iprof_Compiler :: #import "Compiler";
