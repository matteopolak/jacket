// test: skip_on(.WASM, reason = "Iprof has no clock for it")
// Ours: after `select_parent`, the report's highlighted row is the parent's own row.
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);

main :: () {
    for 0..2 I.zones[it].initted = true;

    I.zones[0].name = "outer";
    I.zones[1].name = "middle";
    I.zones[2].name = "inner";

    // Zone 0 calls zone 1, which calls zone 2.
    I.zone_begin(0);
    I.zone_begin(1);
    I.zone_begin(2);
    I.zone_end();
    I.zone_end();
    I.zone_end();
    I.update(true);
    I.set_report_mode(.CALL_GRAPH);
    I.zone_under_cursor = *I.zones[2];
    I.create_report();

    for 1..2 {
        I.select_parent();

        report := I.create_report();
        row := report.records[report.hilight];

        print("% row: % %\n", I.zone_under_cursor.name, to_string(*row.prefix, 1), row.name);
    }

    // Moving the cursor afterwards is not undone.
    I.move_cursor(-10);

    report := I.create_report();

    print("first row: %\n", report.hilight);
}

//= stdout
//| middle row: - middle
//| outer row: - outer
//| first row: 0
