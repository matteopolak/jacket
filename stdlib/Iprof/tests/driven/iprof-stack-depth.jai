#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

calls_of :: (report: *I.Report, zone: *I.Zone) -> float64 {
    for row: report.records if row.zone == zone return row.calls;
    return -1;
}

main :: () {
    I.zones[0].name = "same spelling";
    I.zones[0].initted = true;
    I.zones[1].name = "same spelling";
    I.zones[1].initted = true;
    I.zones[2].name = "middle";
    I.zones[2].initted = true;

    // Zone 0 opened inside itself three deep, with another zone between two of the levels. Zone 1 has
    // the same name and is a different zone.
    I.zone_begin(0);
    I.zone_begin(2);
    I.zone_begin(0);
    I.zone_begin(0);
    I.zone_begin(1);
    I.zone_end();
    I.zone_end();
    I.zone_end();
    I.zone_end();
    I.zone_end();
    I.update(true);
    report := I.create_report();

    assert(report.records.count == 3);
    assert(calls_of(report, *I.zones[0]) == 3 && calls_of(report, *I.zones[1]) == 1 && calls_of(report, *I.zones[2]) == 1);

    for row: report.records assert(row.hier_time >= row.self_time);

    // The call graph of a recursive zone ends and lists the zone itself.
    I.zone_under_cursor = *I.zones[0];
    I.set_report_mode(.CALL_GRAPH);
    graph := I.create_report();

    assert(graph.records.count >= 3);
    found_self := false;
    for row: graph.records if row.prefix == #char "-" && row.zone == *I.zones[0] found_self = true;

    assert(found_self);
    print("ok\n");
}
