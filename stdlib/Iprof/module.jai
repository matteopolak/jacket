// A frame profiler with a text report and an optional overlay.
//
// As a metaprogram plugin (`+Iprof`) it adds zones to your procedures for you. In manual mode
// (`MANUAL_MODE = true`) you name the zones and open and close each one yourself:
//
// 1. Import the module as a client in manual mode. Pass `USE_GRAPHICS = false` to leave out the overlay.
// 2. Give each zone a slot in `zones` (there are 2048): set its `name` and `initted = true`. A zone that
//    is not initted is refused at run time and left out of reports.
// 3. Wrap the code in `zone_begin(index)` and `zone_end()`. Zones nest, and a zone may nest in itself.
// 4. Call `update(true)` once per frame. It closes the frame and files the times away.
// 5. Read the result with `create_report()`, then `log_text_report(report)` or `save_csv_report(report, path)`.
//
// Zones, the open-zone stack and the history are process globals, so zones cannot be opened from
// several threads. Automatic zones on threads other than the one that started the profiler are left out.
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// ZONE_FRAME :: 0;
// ZONE_WORK :: 1;
//
// main :: () {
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
    // Sources: [@katajisto/trueno, first.jai:4]
    IMPORT_MODE := Import_Mode.METAPROGRAM,
    // Zones are started and stopped by hand, with no automatic ones.
    // Sources: [@jblow-stream-2025-04-24-late-night-codeimprovementing, 0:00:24], [@jblow-stream-2023-10-22-delivering-value-people, 0:25:35], [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:18:09]
    MANUAL_MODE := false,
    // Includes the graphical report.
    // Sources: [@jblow-stream-2025-04-24-late-night-codeimprovementing, 0:00:24], [@jblow-stream-2023-10-22-delivering-value-people, 0:25:35], [@jblow-stream-2023-07-21-quality-craftsmanship, 1:59:49]
    USE_GRAPHICS := true,
    // Keeps the history of each value across frames.
    // Sources: [@jblow-stream-2025-04-24-late-night-codeimprovementing, 0:00:24], [@jblow-stream-2023-10-22-delivering-value-people, 0:25:35]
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

// What a report shows for each zone: time spent in the zone itself, time including its callees, call
// counts, or the call graph.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 1:59:49]
Report_Mode :: enum u8 {
    SELF_TIME;
    HIERARCHICAL_TIME;
    CALL_COUNT;
    CALL_GRAPH;
}

// The table `create_report` builds: a title, column headers and one row per zone.
// Sources: [@c4llv07e/jai_projects, graph.jai:20]
Report :: struct {
    title: string;
    title_right: string;
    header: [NUM_HEADER] string;
    hilit_header: s32 = 0;
    records: [..] Report_Line;
    hilight: s64;
}

// A named piece of code to time. In manual mode, fill `name` and set `initted` in a slot of `zones`.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 2:00:04]
Zone :: struct {
    name: string;
    hash: u64;
    filename: string;
    full_path: string;
    line: s64;
    highlevel: *Report_Line;
    #if DO_HISTORY {
        history_self: Zone_Series;
        history_hier: Zone_Series;
        history_calls: Zone_Series;
    }
    visited := false;
    initted := false;
}

#load "../internal/profiling/call-tree.jai";
#load "../internal/profiling/frame-state.jai";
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
#load "../internal/profiling/plugin-state.jai";
#if IMPORT_MODE == .METAPROGRAM #load "instrumentation.jai";
#if USE_GRAPHICS #load "graphics.jai";
