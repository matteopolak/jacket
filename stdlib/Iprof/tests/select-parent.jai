// test: skip_on(.WASM, reason = "Iprof has no clock for it")
// Ours: `select_parent` moves up the call graph, and stays put on a zone with no parent.
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);

busy :: () {
    x := 0;
    for 0..10000 x += it;
}

main :: () {
    for 0..2 I.zones[it].initted = true;

    // Zone 0 calls zone 1, which calls zone 2.
    for 1..8 {
        I.zone_begin(0);
        busy();
        I.zone_begin(1);
        busy();
        I.zone_begin(2);
        busy();
        I.zone_end();
        I.zone_end();
        I.zone_end();
        I.update(true);
    }

    I.set_report_mode(.CALL_GRAPH);
    I.zone_under_cursor = *I.zones[1];
    I.create_report();
    I.select_parent();
    assert(I.zone_under_cursor == *I.zones[0]);

    I.create_report();
    I.select_parent();
    assert(I.zone_under_cursor == *I.zones[0]);
    print("ok\n");
}

//= stdout
//| ok
