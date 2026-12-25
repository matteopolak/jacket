// test: skip_on(.WASM, reason = "Iprof has no clock for it")
// Ours: in manual mode the first update reports a zone's own time, not the whole frame's.
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);

main :: () {
    I.zones[0].name = "work";
    I.zones[0].initted = true;

    start := current_time_monotonic();

    I.zone_begin(0);
    sleep_milliseconds(2);
    I.zone_end();

    around_zone := cast(float64) to_microseconds(current_time_monotonic() - start) / 1000;

    // Time in no zone, far more than in it.
    sleep_milliseconds(cast(s32) around_zone * 20 + 20);
    I.update(true);

    for I.create_report().records assert(it.self_time <= around_zone + 1, "self % ms, the zone lasted at most % ms", it.self_time, around_zone);

    print("ok\n");
}

//= stdout
//| ok
