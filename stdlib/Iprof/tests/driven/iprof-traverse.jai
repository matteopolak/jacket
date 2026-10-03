#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

main :: () {
    // Nothing has been opened: the report is empty.
    I.update(true);
    assert(I.create_report().records.count == 0);

    // Enough zones to make the zone table grow more than once, a pair nested for each of the first hundred.
    for index: 0..201 {
        I.zones[index].initted = true;
    }

    for pair: 0..99 {
        I.zone_begin(pair * 2);
        I.zone_begin(pair * 2 + 1);
        I.zone_end();
        I.zone_end();
    }

    I.zone_begin(200);
    I.zone_end();
    I.zone_begin(201);
    I.zone_end();
    I.update(true);
    report := I.create_report();

    assert(report.records.count == 202);
    seen: [202] bool;

    for row: report.records {
        index := (cast(s64) row.zone - cast(s64) *I.zones[0]) / size_of(I.Zone);

        assert(index >= 0 && index < 202 && !seen[index] && row.calls == 1);
        seen[index] = true;
    }

    // The same zones again, now that the table has grown, are found rather than added twice.
    for index: 0..201 {
        I.zone_begin(index);
        I.zone_end();
    }

    I.update(true);
    assert(I.create_report().records.count == 202);
    print("ok\n");
}
