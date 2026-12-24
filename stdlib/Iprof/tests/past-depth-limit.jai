// test: skip_on(.WASM, reason = "Iprof has no clock for it")
// Ours: zones nested deeper than the profiler tracks are ignored, and the tracked ones still close in order.
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

descend :: (depth: int) {
    I.Automatic_Zone(0);
    if depth > 1 descend(depth - 1);
}

main :: () {
    I.zones[0].initted = true;
    I.zones[1].initted = true;

    descend(I.MAX_DEPTH + 50);

    I.zone_begin(1);
    I.zone_end();
    I.update(true);
    report := I.create_report();

    assert(report.records.count == 2);

    for row: report.records {
        expected: float64 = ifx row.zone == *I.zones[0] then cast(float64) I.MAX_DEPTH else 1;
        assert(row.calls == expected);
    }

    print("ok\n");
}

//= stdout
//| ok
