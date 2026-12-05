#import "Basic";
Env_Output :: #import "Extensions/Environment";
#import "File";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
#if OS == .WINDOWS W :: #import "Windows";
else P :: #import "POSIX";

sleep_for_measurement :: () {
    #if OS == .WINDOWS W.Sleep(10);
    else {
        duration: P.timespec;
        duration.tv_nsec = 10_000_000;
        assert(P.nanosleep(*duration, null) == 0);
    }
}

reference_seconds :: () -> float64 {
    #if OS == .WINDOWS {
        frequency, ticks: W.LARGE_INTEGER;
        assert(W.QueryPerformanceFrequency(*frequency) && W.QueryPerformanceCounter(*ticks));
        return cast(float64) ticks.QuadPart / cast(float64) frequency.QuadPart;
    } else {
        time: P.timespec;

        // macOS declares the clock ids as an enum; Linux declares them as integer constants.
        #if OS == .MACOS assert(P.clock_gettime(.MONOTONIC, *time) == 0);
        else assert(P.clock_gettime(P.CLOCK_MONOTONIC, *time) == 0);

        return cast(float64) time.tv_sec + cast(float64) time.tv_nsec / 1_000_000_000.0;
    }
}

main :: () {
    I.init_runtime();
    I.zones[0].name = "original outer";
    I.zones[0].initted = true;
    I.zones[1].name = "original inner";
    I.zones[1].initted = true;
    I.zone_begin(0);
    inner_before := reference_seconds();

    sleep_for_measurement();
    I.zone_begin(1);

    sleep_for_measurement();
    I.zone_end();
    sleep_for_measurement();
    I.zone_begin(0);

    sleep_for_measurement();
    I.zone_end();
    I.zone_begin(0);
    I.zone_end();
    inner_after := reference_seconds();

    I.zone_end();
    I.update(true);
    report := I.create_report();

    assert(report.records.count == 2);
    outer, inner: *type_of(report.records[0]);

    for *row: report.records {
        if row.zone == *I.zones[0] outer = row;
        if row.zone == *I.zones[1] inner = row;
    }

    assert(outer != null && inner != null && outer.calls == 3 && inner.calls == 1);
    // The report is in milliseconds. The two zones' self times add up to the time inside the outer zone.
    measured := (outer.self_time + inner.self_time) / 1000;

    assert(measured >= 0.025 && measured + 0.00001 >= inner_after - inner_before);
    assert(inner.hier_time <= outer.self_time + inner.self_time);
    assert(inner.hier_time / 1000 >= 0.01 && inner.hier_time / 1000 <= inner_after - inner_before + 0.00001);
    filename := tprint("%/developer-tools-iprof-measured.csv", Env_Output.output_directory());

    I.save_csv_report(report, filename);
    csv, csv_ok := read_entire_file(filename);

    defer free(csv);
    assert(csv_ok && contains(csv, "name,self (ms),hier (ms),calls") && contains(csv, "original outer") && contains(csv, "original inner"));
    I.zones[1000].name = "original persistent node";
    I.zones[1000].initted = true;

    {
        push_allocator(temp);
        I.zone_begin(1000);
        I.zone_end();
    }

    reset_temporary_storage();
    scratch := talloc(16384);

    memset(scratch, #char "X", 16384);
    I.zone_begin(1000);
    I.zone_end();

    for index: 2..321 {
        I.zones[index].name = "original growth zone";
        I.zones[index].initted = true;
        I.zone_begin(index);
        I.zone_end();
    }

    I.zone_begin(0);
    I.zone_end();
    I.update(true);
    grown := I.create_report();

    assert(grown.records.count == 322);
    persistent_calls: float64;
    for row: grown.records if row.zone == *I.zones[1000] persistent_calls = row.calls;

    assert(persistent_calls > 1.99 && persistent_calls < 2.01);
    print("ok\n");
}

#scope_file
#import "String";
