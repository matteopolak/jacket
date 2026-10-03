// Where a graph sits on screen: origin and size.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:19:31]
GraphLocation :: struct {
    x0, y0: float;
    sx, sy: float;
}

// Whether the program's entry point was instrumented.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 2:07:25]
instrumented_entry_point := false;
// The time of the latest update, in seconds.
// Sources: [@jblow-stream-2023-01-31-double-tap-ez-clap, 2:48:28], [@jblow-stream-2022-03-14-ui-situation, 1:27:44], [@jblow-stream-2022-03-13-ui-situation, 0:08:58]
last_update_time: float64;
// Whether the report is to move the cursor to the zone the last report found under it.
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:26:42]
update_cursor := false;
// What is known about each instrumented zone.
// Sources: [@jblow-stream-2023-07-21-quality-craftsmanship, 1:59:59]
zone_infos: [..] Instrumented_Zone;
// The zone the cursor is on.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:27:26]
zone_under_cursor: *Zone;

// Picks what the report and overlay show for each zone.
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
//     set_report_mode(.CALL_COUNT);
//     report := create_report();
//     assert(report.records.count == 1 && report.records[0].calls == 1);
// }
// ```
// Sources: [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:08:35], [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:37:59]
set_report_mode :: (desired: Report_Mode) {
    shown_quantity = desired;
}
