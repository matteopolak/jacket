#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

nested :: (early: bool) {
    I.Automatic_Zone(0);
    if early return;

    I.Automatic_Zone_Guarded(1);
}

calls_of :: (report: *I.Report, zone: *I.Zone) -> float64 {
    for row: report.records if row.zone == zone return row.calls;
    return -1;
}

main :: () {
    I.init_runtime();
    I.zones[0].initted = true;
    I.zones[1].initted = true;
    nested(true);
    nested(false);
    I.update(true);
    report := I.create_report();

    assert(report.records.count == 2);
    assert(calls_of(report, *I.zones[0]) == 2 && calls_of(report, *I.zones[1]) == 1);
    print("ok\n");
}
