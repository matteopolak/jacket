#import "Basic";
P :: #import "POSIX";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

pause :: () {
    duration: P.timespec;
    duration.tv_nsec = 3_000_000;
    assert(P.nanosleep(*duration, null) == 0);
}

main :: () {
    I.zones[0].name = "recursive measured";
    I.zones[0].initted = true;
    I.zones[1].name = "child measured";
    I.zones[1].initted = true;
    I.zone_begin(0);

    pause();
    I.zone_begin(0);

    pause();
    I.zone_end();
    I.zone_begin(1);

    pause();
    I.zone_end();
    I.zone_end();

    I.update(true);
    report := I.create_report();

    assert(report != null && report.records.count == 2);
    found := false;

    for row: report.records if row.zone == *I.zones[0] {
        assert(row.calls == 2 && row.self_time > 0 && row.hier_time > 0);
        assert(row.self_time > 5 && row.hier_time > row.self_time);
        found = true;
    }

    assert(found && I.zones[0].highlevel != null);
    assert(I.zones[0].history_calls.values[0] == 2);
    I.zone_under_cursor = *I.zones[0];
    I.set_report_mode(.CALL_GRAPH);
    graph := I.create_report();

    assert(graph.records.count == 4);
    nested := false;
    for row: graph.records if row.indent == 1 && row.zone == *I.zones[0] nested = true;

    assert(nested);
    I.set_report_mode(.SELF_TIME);

    for frame: 1..130 {
        I.zone_begin(1);
        I.zone_end();
        I.update(true);
    }

    previous := calls_of(I.create_report(), *I.zones[1]);

    assert(previous > 0.99 && previous < 1.01);
    I.zone_begin(1);
    I.zone_begin(1);
    I.zone_end();
    I.zone_end();
    I.update(false);
    assert(calls_of(I.create_report(), *I.zones[1]) < 1.01);
    I.set_cursor(100000);
    report = I.create_report();
    assert(report.title.count > 0 && report.title_right == "current frame");
    assert(report.records.count > 0 && report.hilight == report.records.count - 1);
    print("ok\n");
}

calls_of :: (report: *I.Report, zone: *I.Zone) -> float64 {
    for row: report.records if row.zone == zone return row.calls;
    return -1;
}
