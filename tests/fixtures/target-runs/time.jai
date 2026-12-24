#import "Basic";
#import "POSIX";

check :: () -> bool {
    a := current_time_monotonic();

    sleep_milliseconds(2);
    b := current_time_monotonic();

    assert(to_float64_seconds(b - a) > 0.001, "the monotonic clock did not move");
    assert(to_calendar(current_time_consensus()).year >= 2026, "the date is wrong");

    ts: timespec;

    assert(clock_gettime(cast(clockid_t) CLOCK_MONOTONIC, *ts) == 0 && ts.tv_sec > 0, "clock_gettime");
    assert(clock_getres(cast(clockid_t) CLOCK_REALTIME, *ts) == 0, "clock_getres");
    tv: timeval;

    assert(gettimeofday(*tv, null) == 0 && tv.tv_sec > 1700000000 && tv.tv_usec < 1000000, "gettimeofday");
    assert(time(null) > 1700000000, "time");
    print("time ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
