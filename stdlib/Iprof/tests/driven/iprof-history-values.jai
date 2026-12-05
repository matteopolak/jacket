#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

frame :: (calls: s64) {
    for 1..calls {
        I.zone_begin(0);
        I.zone_end();
    }

    I.update(true);
}

calls_shown :: () -> float64 {
    report := I.create_report();

    assert(report.records.count == 1);
    return report.records[0].calls;
}

main :: () {
    I.zones[0].name = "smoothed";
    I.zones[0].initted = true;

    // The first frames set every smoothing speed to the measured value outright.
    for 1..3 {
        frame(5);
        assert(calls_shown() == 5);
    }

    // After that a new value is blended in: the shown count moves toward it without jumping.
    frame(9);
    blended := calls_shown();

    assert(blended > 5 && blended < 9);
    frame(9);
    assert(calls_shown() > blended);

    // The spread of a zone is a fraction.
    spread := I.create_report().records[0].heat;

    assert(spread >= 0 && spread <= 1);

    // The history of the zone records each frame's calls in its own slot, when history is kept.
    assert(I.zones[0].history_calls.values[0] == 5 && I.zones[0].history_calls.values[3] == 9);

    print("ok\n");
}
